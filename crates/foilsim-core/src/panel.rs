//! Source/vortex panel method for inviscid, incompressible 2D flow.
//!
//! Each panel carries a constant-strength source sheet and the whole body
//! carries one constant-strength vortex sheet. Flow tangency is enforced at
//! every panel midpoint (N equations) and a Kutta condition at the trailing
//! edge closes the system (N + 1 unknowns). The influence matrix depends only
//! on geometry, so it is LU-factorised once and reused for any angle of attack
//! (this is what makes the polar sweeps cheap).

use crate::airfoil::Geometry;
use std::f64::consts::PI;

/// Discretised body: nodes, midpoints, tangents, outward normals and lengths.
#[derive(Clone, Debug)]
pub struct Paneled {
    pub geom: Geometry,
    pub xm: Vec<f64>,
    pub ym: Vec<f64>,
    pub tx: Vec<f64>,
    pub ty: Vec<f64>,
    pub nx: Vec<f64>,
    pub ny: Vec<f64>,
    pub len: Vec<f64>,
    pub perimeter: f64,
}

impl Paneled {
    pub fn new(geom: Geometry) -> Self {
        let m = geom.n();
        let mut p = Paneled {
            xm: vec![0.0; m],
            ym: vec![0.0; m],
            tx: vec![0.0; m],
            ty: vec![0.0; m],
            nx: vec![0.0; m],
            ny: vec![0.0; m],
            len: vec![0.0; m],
            perimeter: 0.0,
            geom,
        };
        for i in 0..m {
            let j = (i + 1) % m;
            let dx = p.geom.x[j] - p.geom.x[i];
            let dy = p.geom.y[j] - p.geom.y[i];
            let len = (dx * dx + dy * dy).sqrt().max(1e-12);
            p.tx[i] = dx / len;
            p.ty[i] = dy / len;
            // Outward normal for a counter-clockwise polygon.
            p.nx[i] = p.ty[i];
            p.ny[i] = -p.tx[i];
            p.xm[i] = 0.5 * (p.geom.x[i] + p.geom.x[j]);
            p.ym[i] = 0.5 * (p.geom.y[i] + p.geom.y[j]);
            p.len[i] = len;
            p.perimeter += len;
        }
        p
    }

    pub fn n(&self) -> usize {
        self.geom.n()
    }

    /// Velocity induced at (x, y) by unit-strength source and vortex sheets on
    /// panel `j`. Returns `(u_source, v_source, u_vortex, v_vortex)`.
    pub fn influence(&self, x: f64, y: f64, j: usize) -> (f64, f64, f64, f64) {
        let k = (j + 1) % self.n();
        panel_influence(
            x,
            y,
            self.geom.x[j],
            self.geom.y[j],
            self.geom.x[k],
            self.geom.y[k],
        )
    }

    /// Build the (N+1)x(N+1) influence matrix.
    pub fn build_matrix(&self) -> Vec<Vec<f64>> {
        let m = self.n();
        let eps = 1e-6;
        let mut a = vec![vec![0.0; m + 1]; m + 1];

        for i in 0..m {
            let px = self.xm[i] + eps * self.nx[i];
            let py = self.ym[i] + eps * self.ny[i];
            for j in 0..m {
                let (us, vs, uv, vv) = self.influence(px, py, j);
                a[i][j] = us * self.nx[i] + vs * self.ny[i];
                a[i][m] += uv * self.nx[i] + vv * self.ny[i];
            }
        }

        // Kutta condition: tangential velocity is equal and opposite on the two
        // panels adjacent to the trailing edge.
        let i0 = 0;
        let i1 = m - 1;
        let p0x = self.xm[i0] + eps * self.nx[i0];
        let p0y = self.ym[i0] + eps * self.ny[i0];
        let p1x = self.xm[i1] + eps * self.nx[i1];
        let p1y = self.ym[i1] + eps * self.ny[i1];
        for j in 0..m {
            let (us0, vs0, uv0, vv0) = self.influence(p0x, p0y, j);
            let (us1, vs1, uv1, vv1) = self.influence(p1x, p1y, j);
            a[m][j] = us0 * self.tx[i0] + vs0 * self.ty[i0] + us1 * self.tx[i1] + vs1 * self.ty[i1];
            a[m][m] +=
                uv0 * self.tx[i0] + vv0 * self.ty[i0] + uv1 * self.tx[i1] + vv1 * self.ty[i1];
        }
        a
    }

    /// Right-hand side for a unit freestream at `alpha_deg`.
    pub fn rhs(&self, alpha_deg: f64) -> Vec<f64> {
        let a = alpha_deg.to_radians();
        let (ca, sa) = (a.cos(), a.sin());
        let m = self.n();
        let mut b = vec![0.0; m + 1];
        for i in 0..m {
            b[i] = -(ca * self.nx[i] + sa * self.ny[i]);
        }
        let (i0, i1) = (0, m - 1);
        b[m] = -((ca * self.tx[i0] + sa * self.ty[i0]) + (ca * self.tx[i1] + sa * self.ty[i1]));
        b
    }

    /// Evaluate the flow solution for one angle of attack using a
    /// pre-factorised matrix.
    pub fn solve_with(&self, lu: &Lu, alpha_deg: f64) -> PanelSolution {
        let b = self.rhs(alpha_deg);
        let x = lu.solve(&b);
        self.post_process(&x, alpha_deg)
    }

    fn post_process(&self, x: &[f64], alpha_deg: f64) -> PanelSolution {
        let m = self.n();
        let sigma = &x[..m];
        let gamma = x[m];
        let a = alpha_deg.to_radians();
        let (ca, sa) = (a.cos(), a.sin());
        let eps = 1e-6;

        let mut vt = vec![0.0; m];
        let mut cp = vec![0.0; m];
        let mut cl = 0.0;
        let mut cd = 0.0;
        let mut circulation = 0.0;
        let mut cm = 0.0;

        for i in 0..m {
            // Evaluate just outside the surface to avoid the sheet singularity.
            let px = self.xm[i] + eps * self.nx[i];
            let py = self.ym[i] + eps * self.ny[i];
            let mut u = ca;
            let mut v = sa;
            for (j, &sj) in sigma.iter().enumerate() {
                let (us, vs, uv, vv) = self.influence(px, py, j);
                u += sj * us + gamma * uv;
                v += sj * vs + gamma * vv;
            }
            vt[i] = u * self.tx[i] + v * self.ty[i];
            let speed2 = u * u + v * v;
            cp[i] = 1.0 - speed2;
            circulation += vt[i] * self.len[i];

            // Pressure force (-Cp * n) integrated around the body.
            let fx = -cp[i] * self.nx[i] * self.len[i];
            let fy = -cp[i] * self.ny[i] * self.len[i];
            cl += fy;
            cd += fx;
            cm += (self.xm[i] - 0.25) * fy - self.ym[i] * fx;
        }

        PanelSolution {
            sigma: sigma.to_vec(),
            gamma,
            vt,
            cp,
            cl,
            cd,
            circulation,
            cm,
        }
    }
}

/// Velocity induced by unit source + unit vortex sheets on one panel.
pub fn panel_influence(x: f64, y: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> (f64, f64, f64, f64) {
    let r1x = x - x1;
    let r1y = y - y1;
    let r2x = x - x2;
    let r2y = y - y2;
    let r1sq = (r1x * r1x + r1y * r1y).max(1e-24);
    let r2sq = (r2x * r2x + r2y * r2y).max(1e-24);
    let th1 = r1y.atan2(r1x);
    let th2 = r2y.atan2(r2x);
    let mut dth = th2 - th1;
    while dth > PI {
        dth -= 2.0 * PI;
    }
    while dth <= -PI {
        dth += 2.0 * PI;
    }
    let ln = (r1sq / r2sq).ln();
    let inv4pi = 0.25 / PI;
    let inv2pi = 0.5 / PI;
    // Source sheet (sigma = 1).
    let us = ln * inv4pi;
    let vs = dth * inv2pi;
    // Vortex sheet (gamma = 1, positive counter-clockwise).
    let uv = -dth * inv2pi;
    let vv = ln * inv4pi;
    (us, vs, uv, vv)
}

/// Solution of the panel system.
#[derive(Clone, Debug)]
pub struct PanelSolution {
    /// Source strength per panel.
    pub sigma: Vec<f64>,
    /// Global vortex strength.
    pub gamma: f64,
    /// Tangential speed at each panel midpoint (freestream = 1).
    pub vt: Vec<f64>,
    /// Pressure coefficient at each panel midpoint.
    pub cp: Vec<f64>,
    /// Lift coefficient from pressure integration.
    pub cl: f64,
    /// Drag coefficient from pressure integration (inviscid).
    pub cd: f64,
    /// Circulation around the body.
    pub circulation: f64,
    /// Pitching moment coefficient about the quarter chord.
    pub cm: f64,
}

/// LU decomposition with partial pivoting.
#[derive(Clone, Debug)]
pub struct Lu {
    a: Vec<Vec<f64>>,
    perm: Vec<usize>,
}

impl Lu {
    pub fn factor(matrix: &[Vec<f64>]) -> Self {
        let n = matrix.len();
        let mut a = matrix.to_vec();
        let mut perm: Vec<usize> = (0..n).collect();
        for k in 0..n {
            let mut piv = k;
            for r in (k + 1)..n {
                if a[r][k].abs() > a[piv][k].abs() {
                    piv = r;
                }
            }
            if piv != k {
                a.swap(k, piv);
                perm.swap(k, piv);
            }
            let d = a[k][k];
            if d.abs() < 1e-14 {
                continue;
            }
            for r in (k + 1)..n {
                let f = a[r][k] / d;
                if f != 0.0 {
                    a[r][k] = f;
                    for c in (k + 1)..n {
                        a[r][c] -= f * a[k][c];
                    }
                }
            }
        }
        Lu { a, perm }
    }

    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.a.len();
        let mut x: Vec<f64> = (0..n).map(|i| b[self.perm[i]]).collect();
        for i in 0..n {
            for j in 0..i {
                x[i] -= self.a[i][j] * x[j];
            }
        }
        for i in (0..n).rev() {
            for j in (i + 1)..n {
                x[i] -= self.a[i][j] * x[j];
            }
            x[i] /= self.a[i][i];
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airfoil::{generate, ShapeKind};

    fn solve(kind: ShapeKind, camber: f64, thickness: f64, alpha: f64) -> PanelSolution {
        let g = generate(kind, camber, thickness, 60);
        let p = Paneled::new(g);
        let lu = Lu::factor(&p.build_matrix());
        p.solve_with(&lu, alpha)
    }

    #[test]
    fn symmetric_airfoil_zero_lift_at_zero_alpha() {
        let s = solve(ShapeKind::Airfoil, 0.0, 0.12, 0.0);
        assert!(s.cl.abs() < 0.03, "cl = {}", s.cl);
    }

    #[test]
    fn lift_increases_with_alpha() {
        let mut prev = f64::NEG_INFINITY;
        for a in [-8.0, -4.0, 0.0, 4.0, 8.0] {
            let s = solve(ShapeKind::Airfoil, 0.0, 0.12, a);
            if a >= 0.0 {
                assert!(s.cl > prev, "cl should increase at {a}: {}", s.cl);
            }
            prev = s.cl;
        }
    }

    #[test]
    fn naca0012_lift_slope() {
        // Thin-airfoil slope is ~0.11 / degree; the panel method should be close.
        let s4 = solve(ShapeKind::Airfoil, 0.0, 0.12, 4.0);
        let slope = s4.cl / 4.0;
        assert!(slope > 0.09 && slope < 0.13, "slope per deg = {slope}");
    }

    #[test]
    fn camber_gives_positive_lift_at_zero_alpha() {
        let s = solve(ShapeKind::Airfoil, 0.06, 0.12, 0.0);
        assert!(s.cl > 0.4, "cambered cl = {}", s.cl);
    }

    #[test]
    fn kutta_joukowski_consistency() {
        // Pressure-integrated lift should match the circulation-based lift.
        let s = solve(ShapeKind::Airfoil, 0.02, 0.12, 5.0);
        let cl_kj = -2.0 * s.circulation;
        assert!(
            (s.cl - cl_kj).abs() < 0.05,
            "cl = {}, cl_kj = {}",
            s.cl,
            cl_kj
        );
    }

    #[test]
    fn lu_solves_known_system() {
        let a = vec![
            vec![4.0, 3.0, 2.0],
            vec![1.0, 5.0, 7.0],
            vec![2.0, 2.0, 9.0],
        ];
        let b = vec![1.0, 2.0, 3.0];
        let lu = Lu::factor(&a);
        let x = lu.solve(&b);
        for i in 0..3 {
            let mut sum = 0.0;
            for j in 0..3 {
                sum += a[i][j] * x[j];
            }
            assert!((sum - b[i]).abs() < 1e-10);
        }
    }
}
