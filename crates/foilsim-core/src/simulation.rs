//! High-level simulation facade tying geometry, flow solver, atmosphere and
//! engineering corrections together.

use crate::airfoil::{generate, Geometry, ShapeKind};
use crate::atmosphere::{atmosphere, Atmosphere, Planet};
use crate::field::{trace_streamline, FlowField, ParticleSystem};
use crate::panel::{Lu, PanelSolution, Paneled};
use std::f64::consts::{PI, TAU};

/// Switches for the FoilSim-style analysis corrections.
#[derive(Clone, Copy, Debug)]
pub struct AnalysisFlags {
    pub stall: bool,
    pub aspect: bool,
    pub induced: bool,
    pub reynolds: bool,
    pub compressibility: bool,
}

impl Default for AnalysisFlags {
    fn default() -> Self {
        Self {
            stall: true,
            aspect: true,
            induced: true,
            reynolds: true,
            compressibility: true,
        }
    }
}

impl AnalysisFlags {
    pub fn bits(self) -> u32 {
        (self.stall as u32)
            | (self.aspect as u32) << 1
            | (self.induced as u32) << 2
            | (self.reynolds as u32) << 3
            | (self.compressibility as u32) << 4
    }

    pub fn from_bits(bits: u32) -> Self {
        Self {
            stall: bits & 1 != 0,
            aspect: bits & 2 != 0,
            induced: bits & 4 != 0,
            reynolds: bits & 8 != 0,
            compressibility: bits & 16 != 0,
        }
    }
}

/// All user-adjustable inputs.
#[derive(Clone, Copy, Debug)]
pub struct SimConfig {
    pub shape: ShapeKind,
    /// Camber as a fraction of chord.
    pub camber: f64,
    /// Thickness as a fraction of chord.
    pub thickness: f64,
    pub alpha_deg: f64,
    /// Airspeed, m/s.
    pub speed: f64,
    /// Altitude (or depth), m.
    pub altitude: f64,
    pub planet: Planet,
    pub custom_density: f64,
    /// Wing chord, m.
    pub chord: f64,
    /// Wing span, m.
    pub span: f64,
    /// Spin rate for the cylinder, rpm.
    pub spin_rpm: f64,
    pub flags: AnalysisFlags,
    /// Panels per surface.
    pub half_panels: usize,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            shape: ShapeKind::Airfoil,
            camber: 0.02,
            thickness: 0.12,
            alpha_deg: 4.0,
            speed: 30.0,
            altitude: 1_000.0,
            planet: Planet::Earth,
            custom_density: 1.225,
            chord: 1.0,
            span: 6.0,
            spin_rpm: 1_500.0,
            flags: AnalysisFlags::default(),
            half_panels: 60,
        }
    }
}

/// One surface sample for plotting / pressure colouring.
#[derive(Clone, Copy, Debug)]
pub struct SurfacePoint {
    pub x: f64,
    pub y: f64,
    pub cp: f64,
    /// Speed ratio V/Vinf.
    pub v: f64,
    pub upper: bool,
}

/// Computed results for the current configuration.
#[derive(Clone, Copy, Debug)]
pub struct SimOutput {
    pub cl: f64,
    pub cd: f64,
    pub lift: f64,
    pub drag: f64,
    pub re: f64,
    pub ld: f64,
    pub mach: f64,
    pub q: f64,
    pub area: f64,
    pub aspect_ratio: f64,
    pub rho: f64,
    pub temperature: f64,
    pub pressure: f64,
    pub viscosity: f64,
    pub sound_speed: f64,
    pub cl_2d: f64,
    pub cd_pressure: f64,
    pub alpha_stall: f64,
    pub cm: f64,
}

impl Default for SimOutput {
    fn default() -> Self {
        Self {
            cl: 0.0,
            cd: 0.0,
            lift: 0.0,
            drag: 0.0,
            re: 0.0,
            ld: 0.0,
            mach: 0.0,
            q: 0.0,
            area: 0.0,
            aspect_ratio: 0.0,
            rho: 0.0,
            temperature: 0.0,
            pressure: 0.0,
            viscosity: 0.0,
            sound_speed: 0.0,
            cl_2d: 0.0,
            cd_pressure: 0.0,
            alpha_stall: 0.0,
            cm: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct AeroResult {
    cl: f64,
    cd: f64,
    cl_2d: f64,
    cd_pressure: f64,
    cm: f64,
}

/// Complete, self-contained simulation state.
pub struct Simulation {
    pub config: SimConfig,
    pub panels: Paneled,
    pub solution: PanelSolution,
    pub field: FlowField,
    pub surface: Vec<SurfacePoint>,
    pub output: SimOutput,
    pub particles: ParticleSystem,
}

impl Simulation {
    pub fn new() -> Self {
        let config = SimConfig::default();
        let geom = generate(
            config.shape,
            config.camber,
            config.thickness,
            config.half_panels,
        );
        let panels = Paneled::new(geom);
        let lu = Lu::factor(&panels.build_matrix());
        let solution = panels.solve_with(&lu, config.alpha_deg);
        let field = FlowField::from_solution(&panels, &solution, config.alpha_deg, 0.0, (0.5, 0.0));
        let mut sim = Simulation {
            config,
            panels,
            solution,
            field,
            surface: Vec::new(),
            output: SimOutput::default(),
            particles: ParticleSystem::new(900, (-1.7, 2.5, -0.95, 0.95)),
        };
        sim.solve();
        sim
    }

    /// Physical chord used by the display (geometry is chord-normalised).
    pub fn atmosphere(&self) -> Atmosphere {
        atmosphere(
            self.config.planet,
            self.config.altitude,
            self.config.custom_density,
        )
    }

    pub fn area(&self) -> f64 {
        self.config.chord * self.config.span
    }

    pub fn aspect_ratio(&self) -> f64 {
        (self.config.span / self.config.chord).max(0.1)
    }

    /// Stall angle for the current shape.
    pub fn stall_angle(&self) -> f64 {
        12.0 + 25.0 * self.config.camber.clamp(0.0, 0.2)
    }

    pub fn stall_angle_neg(&self) -> f64 {
        -(10.0 + 15.0 * self.config.camber.clamp(0.0, 0.2))
    }

    /// Recompute the whole solution.
    pub fn solve(&mut self) {
        let atmo = self.atmosphere();
        let geom = generate(
            self.config.shape,
            self.config.camber,
            self.config.thickness,
            self.config.half_panels,
        );
        let panels = Paneled::new(geom);
        let lu = Lu::factor(&panels.build_matrix());

        let alpha = self.config.alpha_deg;
        let sol = panels.solve_with(&lu, alpha);
        let a_s = self.stall_angle();
        let a_sn = self.stall_angle_neg();
        let cl_s = panels.solve_with(&lu, a_s).cl;
        let cl_sn = panels.solve_with(&lu, a_sn).cl;
        let aero = eval_aero(&self.config, &atmo, alpha, &sol, cl_s, cl_sn);

        // Visualisation field (adds Magnus circulation for spinning bodies).
        let spin_circulation = if self.config.shape == ShapeKind::Cylinder {
            let omega = self.config.spin_rpm * TAU / 60.0;
            let r = 0.5 * self.config.chord;
            TAU * omega * r * r
        } else {
            0.0
        };
        self.field = FlowField::from_solution(&panels, &sol, alpha, spin_circulation, (0.5, 0.0));

        self.surface.clear();
        let m = panels.n();
        for i in 0..m {
            self.surface.push(SurfacePoint {
                x: panels.xm[i],
                y: panels.ym[i],
                cp: sol.cp[i],
                v: sol.vt[i].abs(),
                upper: i < m / 2,
            });
        }

        let q = 0.5 * atmo.density * self.config.speed * self.config.speed;
        let area = self.area();
        let ar = self.aspect_ratio();
        let re = atmo.density * self.config.speed * self.config.chord / atmo.viscosity.max(1e-12);
        let mach = self.config.speed / atmo.sound_speed.max(1e-9);
        self.output = SimOutput {
            cl: aero.cl,
            cd: aero.cd,
            lift: q * area * aero.cl,
            drag: q * area * aero.cd,
            re,
            ld: aero.cl / aero.cd.max(1e-6),
            mach,
            q,
            area,
            aspect_ratio: ar,
            rho: atmo.density,
            temperature: atmo.temperature,
            pressure: atmo.pressure,
            viscosity: atmo.viscosity,
            sound_speed: atmo.sound_speed,
            cl_2d: aero.cl_2d,
            cd_pressure: aero.cd_pressure,
            alpha_stall: a_s,
            cm: aero.cm,
        };

        self.panels = panels;
        self.solution = sol;
    }

    /// Advance the visualisation particles.
    pub fn step_particles(&mut self, dt: f64) {
        let Simulation {
            field,
            particles,
            panels,
            ..
        } = self;
        particles.step(field, &panels.geom, dt.clamp(0.0, 0.05));
    }

    /// Trace a streamline through the current field.
    pub fn trace_streamline(&self, x0: f64, y0: f64, steps: usize, ds: f64) -> Vec<(f64, f64)> {
        trace_streamline(
            &self.field,
            &self.panels.geom,
            x0,
            y0,
            steps,
            ds,
            (-1.7, 2.5, -0.95, 0.95),
        )
    }

    /// Sample a Cp grid for the pressure heat-map (row-major, y from ymin up).
    pub fn pressure_grid(&self, nx: usize, ny: usize, rect: (f64, f64, f64, f64)) -> Vec<f32> {
        let (x0, x1, y0, y1) = rect;
        let mut out = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            let y = y0 + (y1 - y0) * (j as f64 + 0.5) / ny as f64;
            for i in 0..nx {
                let x = x0 + (x1 - x0) * (i as f64 + 0.5) / nx as f64;
                let (u, v) = self.field.velocity(x, y);
                out.push((1.0 - (u * u + v * v)) as f32);
            }
        }
        out
    }

    /// Lift/drag sweep across angles of attack. Reuses one LU factorisation.
    pub fn sweep_alpha(&self, a0: f64, a1: f64, n: usize) -> Vec<(f64, f64, f64)> {
        let n = n.max(2);
        let atmo = self.atmosphere();
        let cfg = self.config;
        let geom = generate(cfg.shape, cfg.camber, cfg.thickness, cfg.half_panels);
        let panels = Paneled::new(geom);
        let lu = Lu::factor(&panels.build_matrix());
        let cl_s = panels.solve_with(&lu, self.stall_angle()).cl;
        let cl_sn = panels.solve_with(&lu, self.stall_angle_neg()).cl;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let a = a0 + (a1 - a0) * i as f64 / (n - 1) as f64;
            let sol = panels.solve_with(&lu, a);
            let r = eval_aero(&cfg, &atmo, a, &sol, cl_s, cl_sn);
            out.push((a, r.cl, r.cd));
        }
        out
    }
}

impl Default for Simulation {
    fn default() -> Self {
        Self::new()
    }
}

/// Profile drag coefficient as a function of Reynolds number and lift.
fn profile_drag(re: f64, cl: f64) -> f64 {
    let re_factor = (5.0e5 / re.max(1.0e4)).powf(0.15).clamp(0.55, 2.6);
    let base = 0.0055 * re_factor;
    let cl_term = 0.0028 * (cl.abs() / 1.2).powi(4);
    base + cl_term
}

/// Drag coefficient of a circular cylinder as a function of Reynolds number.
fn cylinder_drag(re: f64) -> f64 {
    if re < 2.0e5 {
        1.2
    } else if re < 4.0e5 {
        1.2 - 0.8 * (re - 2.0e5) / 2.0e5
    } else if re < 1.0e6 {
        0.4 - 0.05 * (re - 4.0e5) / 6.0e5
    } else {
        0.35
    }
}

/// Apply the FoilSim-style corrections and return the final coefficients.
fn eval_aero(
    cfg: &SimConfig,
    atmo: &Atmosphere,
    alpha: f64,
    sol: &PanelSolution,
    cl_stall_pos: f64,
    cl_stall_neg: f64,
) -> AeroResult {
    let ar = (cfg.span / cfg.chord).max(0.1);
    let re = atmo.density * cfg.speed * cfg.chord / atmo.viscosity.max(1e-12);
    let mach = (cfg.speed / atmo.sound_speed.max(1e-9)).min(5.0);
    let a_s = 12.0 + 25.0 * cfg.camber.clamp(0.0, 0.2);
    let a_sn = 10.0 + 15.0 * cfg.camber.clamp(0.0, 0.2);

    let (mut cl, cd) = match cfg.shape {
        ShapeKind::Cylinder => {
            let r = 0.5 * cfg.chord;
            let omega = cfg.spin_rpm * TAU / 60.0;
            let spin_ratio = omega * r / cfg.speed.max(1e-6);
            let cl = (TAU * spin_ratio).min(4.0);
            let mut cd = cylinder_drag(re);
            if cfg.flags.induced {
                cd += cl * cl / (PI * ar * 0.9);
            }
            (cl, cd)
        }
        _ => {
            let mut cl = sol.cl;
            if cfg.flags.stall {
                let abs_a = alpha.abs().min(90.0);
                let a_lim = if alpha >= 0.0 { a_s } else { a_sn };
                if abs_a > a_lim {
                    // Decay from the lift at the stall break, blending in a
                    // flat-plate sign term so the curve stays continuous at
                    // stall and reaches zero at +/-90 degrees.
                    let cl_break = if alpha >= 0.0 {
                        cl_stall_pos
                    } else {
                        cl_stall_neg
                    };
                    let t = ((abs_a - a_lim) / (90.0 - a_lim)).clamp(0.0, 1.0);
                    let decay = (t * PI / 2.0).cos().powi(3);
                    let flat_plate = (2.0 * alpha.to_radians()).sin();
                    cl = cl_break * decay + flat_plate * (1.0 - decay) * 0.35;
                }
            }
            if cfg.flags.aspect {
                cl *= ar / (ar + 2.0);
            }
            if cfg.flags.compressibility {
                let m = mach.min(0.85);
                cl /= (1.0 - m * m).sqrt();
            }

            let re_drag = if cfg.flags.reynolds { re } else { 5.0e6 };
            let mut cd = profile_drag(re_drag, cl);

            if cfg.flags.induced {
                cd += cl * cl / (PI * ar * 0.9);
            }
            if cfg.flags.stall && alpha.abs() > a_s {
                let t = ((alpha.abs() - a_s) / (90.0 - a_s)).clamp(0.0, 1.0);
                cd += 0.55 * t * t;
            }
            if cfg.flags.compressibility && mach > 0.7 {
                let t = (mach - 0.7) / 0.25;
                cd += 0.02 * t * t;
            }
            (cl, cd)
        }
    };

    // Keep coefficients finite for degenerate inputs.
    if !cl.is_finite() {
        cl = 0.0;
    }
    let cd = if cd.is_finite() { cd.max(1e-4) } else { 1e-4 };

    AeroResult {
        cl,
        cd,
        cl_2d: sol.cl,
        cd_pressure: sol.cd,
        cm: sol.cm,
    }
}

/// Convenience: outline used for drawing.
pub fn outline(sim: &Simulation) -> &Geometry {
    &sim.panels.geom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_simulation_produces_lift() {
        let sim = Simulation::new();
        assert!(sim.output.cl > 0.1, "cl = {}", sim.output.cl);
        assert!(sim.output.lift > 0.0);
        assert!(sim.output.re > 1e4);
        assert!(sim.output.cd > 0.0);
    }

    #[test]
    fn speed_scales_lift_quadratically() {
        let mut sim = Simulation::new();
        // Isolate the q = 1/2 rho V^2 scaling from Re/Mach corrections.
        sim.config.flags.compressibility = false;
        sim.config.flags.reynolds = false;
        sim.config.speed = 20.0;
        sim.solve();
        let l1 = sim.output.lift;
        sim.config.speed = 40.0;
        sim.solve();
        let l2 = sim.output.lift;
        assert!((l2 / l1 - 4.0).abs() < 0.01, "ratio = {}", l2 / l1);
    }

    #[test]
    fn altitude_reduces_reynolds() {
        let mut sim = Simulation::new();
        sim.config.altitude = 0.0;
        sim.solve();
        let re0 = sim.output.re;
        sim.config.altitude = 10_000.0;
        sim.solve();
        assert!(sim.output.re < re0);
    }

    #[test]
    fn stall_limits_lift() {
        let mut sim = Simulation::new();
        sim.config.alpha_deg = 13.0; // just past the stall break
        sim.solve();
        let cl_peak = sim.output.cl;
        sim.config.alpha_deg = 25.0;
        sim.solve();
        assert!(
            sim.output.cl < cl_peak,
            "post-stall cl {} should be below peak {}",
            sim.output.cl,
            cl_peak
        );
        sim.config.alpha_deg = 40.0;
        sim.solve();
        assert!(sim.output.cl < 0.85, "deep stall cl = {}", sim.output.cl);
    }

    #[test]
    fn sweep_is_monotonic_before_stall() {
        let sim = Simulation::new();
        let sweep = sim.sweep_alpha(-4.0, 4.0, 9);
        assert_eq!(sweep.len(), 9);
        assert!(sweep[8].1 > sweep[0].1);
        for w in sweep.windows(2) {
            assert!(w[1].1 > w[0].1);
            assert!(w[1].2 >= 0.0);
        }
    }

    #[test]
    fn cylinder_magnus_lift() {
        let mut sim = Simulation::new();
        sim.config.shape = ShapeKind::Cylinder;
        sim.config.spin_rpm = 3000.0;
        sim.config.speed = 20.0;
        sim.solve();
        assert!(sim.output.cl > 0.5, "magnus cl = {}", sim.output.cl);
    }

    #[test]
    fn pressure_grid_dimensions() {
        let sim = Simulation::new();
        let g = sim.pressure_grid(32, 16, (-1.0, 2.0, -0.8, 0.8));
        assert_eq!(g.len(), 32 * 16);
        assert!(g.iter().all(|v| v.is_finite()));
    }
}
