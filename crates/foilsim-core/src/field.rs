//! Flow field sampling, particle advection and streamline tracing.

use crate::airfoil::Geometry;
use crate::panel::{PanelSolution, Paneled};
use std::f64::consts::PI;

/// A frozen snapshot of the flow for a given geometry and angle of attack.
#[derive(Clone, Debug)]
pub struct FlowField {
    pub panels: Paneled,
    pub sigma: Vec<f64>,
    pub gamma: f64,
    pub alpha_deg: f64,
    /// Extra point-vortex circulation (e.g. a spinning cylinder).
    pub spin_circulation: f64,
    pub center: (f64, f64),
}

impl FlowField {
    pub fn from_solution(
        panels: &Paneled,
        sol: &PanelSolution,
        alpha_deg: f64,
        spin_circulation: f64,
        center: (f64, f64),
    ) -> Self {
        FlowField {
            panels: panels.clone(),
            sigma: sol.sigma.clone(),
            gamma: sol.gamma,
            alpha_deg,
            spin_circulation,
            center,
        }
    }

    /// Local velocity in chord-normalised units (freestream magnitude = 1).
    pub fn velocity(&self, x: f64, y: f64) -> (f64, f64) {
        let a = self.alpha_deg.to_radians();
        let mut u = a.cos();
        let mut v = a.sin();
        for j in 0..self.panels.n() {
            let (us, vs, uv, vv) = self.panels.influence(x, y, j);
            u += self.sigma[j] * us + self.gamma * uv;
            v += self.sigma[j] * vs + self.gamma * vv;
        }
        if self.spin_circulation != 0.0 {
            let dx = x - self.center.0;
            let dy = y - self.center.1;
            let r2 = (dx * dx + dy * dy).max(1e-8);
            let k = self.spin_circulation / (2.0 * PI * r2);
            u -= k * dy;
            v += k * dx;
        }
        (u, v)
    }

    /// Speed magnitude, useful for colouring.
    pub fn speed(&self, x: f64, y: f64) -> f64 {
        let (u, v) = self.velocity(x, y);
        (u * u + v * v).sqrt()
    }
}

/// Lightweight deterministic RNG so the simulation has no dependencies.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }

    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Advected tracer particles used for the animated flow view.
#[derive(Clone, Debug)]
pub struct ParticleSystem {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub u: Vec<f64>,
    pub v: Vec<f64>,
    pub speed: Vec<f64>,
    pub xmin: f64,
    pub xmax: f64,
    pub ymin: f64,
    pub ymax: f64,
    rng: Rng,
}

impl ParticleSystem {
    pub fn new(count: usize, bounds: (f64, f64, f64, f64)) -> Self {
        let mut ps = ParticleSystem {
            x: vec![0.0; count],
            y: vec![0.0; count],
            u: vec![0.0; count],
            v: vec![0.0; count],
            speed: vec![0.0; count],
            xmin: bounds.0,
            xmax: bounds.1,
            ymin: bounds.2,
            ymax: bounds.3,
            rng: Rng::new(0x9E3779B97F4A7C15),
        };
        for i in 0..count {
            ps.respawn(i, true);
        }
        ps
    }

    pub fn len(&self) -> usize {
        self.x.len()
    }

    pub fn is_empty(&self) -> bool {
        self.x.is_empty()
    }

    pub fn set_count(&mut self, count: usize) {
        let old = self.len();
        self.x.resize(count, 0.0);
        self.y.resize(count, 0.0);
        self.u.resize(count, 0.0);
        self.v.resize(count, 0.0);
        self.speed.resize(count, 0.0);
        for i in old..count {
            self.respawn(i, true);
        }
    }

    fn respawn(&mut self, i: usize, upstream_only: bool) {
        let span = self.xmax - self.xmin;
        let x = if upstream_only {
            self.xmin + self.rng.next_f64() * span * 0.25
        } else {
            self.xmin + self.rng.next_f64() * span
        };
        self.x[i] = x;
        self.y[i] = self.ymin + self.rng.next_f64() * (self.ymax - self.ymin);
        self.u[i] = 1.0;
        self.v[i] = 0.0;
        self.speed[i] = 1.0;
    }

    /// Advance particles with explicit Euler steps (cheap and stable enough
    /// for visualisation at this step size).
    pub fn step(&mut self, field: &FlowField, body: &Geometry, dt: f64) {
        for i in 0..self.len() {
            let (mut px, mut py) = (self.x[i], self.y[i]);
            let (u, v) = field.velocity(px, py);
            px += u * dt;
            py += v * dt;
            if body.contains(px, py)
                || px > self.xmax
                || px < self.xmin
                || py < self.ymin
                || py > self.ymax
            {
                self.respawn(i, true);
            } else {
                self.x[i] = px;
                self.y[i] = py;
                self.u[i] = u;
                self.v[i] = v;
                self.speed[i] = (u * u + v * v).sqrt();
            }
        }
    }
}

/// Integrate a streamline from a seed point with RK2. Stops at the body or the
/// edge of the sampling box.
#[allow(clippy::too_many_arguments)]
pub fn trace_streamline(
    field: &FlowField,
    body: &Geometry,
    x0: f64,
    y0: f64,
    steps: usize,
    ds: f64,
    bounds: (f64, f64, f64, f64),
) -> Vec<(f64, f64)> {
    let mut pts = Vec::with_capacity(steps + 1);
    let (mut x, mut y) = (x0, y0);
    if body.contains(x, y) {
        return pts;
    }
    pts.push((x, y));
    for _ in 0..steps {
        let (u1, v1) = field.velocity(x, y);
        let (u2, v2) = field.velocity(x + 0.5 * ds * u1, y + 0.5 * ds * v1);
        x += ds * u2;
        y += ds * v2;
        if !(x.is_finite() && y.is_finite())
            || body.contains(x, y)
            || x < bounds.0
            || x > bounds.1
            || y < bounds.2
            || y > bounds.3
        {
            break;
        }
        pts.push((x, y));
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airfoil::{generate, ShapeKind};
    use crate::panel::{Lu, Paneled};

    #[test]
    fn field_far_upstream_approaches_freestream() {
        let g = generate(ShapeKind::Airfoil, 0.02, 0.12, 40);
        let p = Paneled::new(g);
        let lu = Lu::factor(&p.build_matrix());
        let sol = p.solve_with(&lu, 4.0);
        let field = FlowField::from_solution(&p, &sol, 4.0, 0.0, (0.5, 0.0));
        let (u, v) = field.velocity(-5.0, 0.0);
        assert!((u - 4f64.to_radians().cos()).abs() < 0.05);
        assert!((v - 4f64.to_radians().sin()).abs() < 0.05);
    }

    #[test]
    fn particles_stay_outside_body() {
        let g = generate(ShapeKind::Airfoil, 0.02, 0.12, 40);
        let p = Paneled::new(g.clone());
        let lu = Lu::factor(&p.build_matrix());
        let sol = p.solve_with(&lu, 3.0);
        let field = FlowField::from_solution(&p, &sol, 3.0, 0.0, (0.5, 0.0));
        let mut ps = ParticleSystem::new(200, (-1.5, 2.0, -0.8, 0.8));
        for _ in 0..40 {
            ps.step(&field, &g, 0.01);
        }
        for i in 0..ps.len() {
            assert!(!g.contains(ps.x[i], ps.y[i]));
        }
    }
}
