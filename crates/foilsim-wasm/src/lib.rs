//! WebAssembly ABI for the FoilSim-RS web front end.
//!
//! No wasm-bindgen: the module exports plain C functions plus its linear
//! memory. JavaScript reads results out of memory with typed-array views.
//!
//! Buffer layout (all `f32`):
//! * surface:  `[x, y, cp, v, upper]` per panel (stride 5)
//! * outline:  `[x, y]` per node (stride 2)
//! * particles:`[x, y, u, v, speed]` per particle (stride 5)
//! * trace:    `[x, y]` per point (stride 2)
//! * sweep:    `[alpha, cl, cd]` per sample (stride 3)
//! * grid:     `[cp]` row-major, ny rows from ymin to ymax

use foilsim_core::airfoil::ShapeKind;
use foilsim_core::atmosphere::Planet;
use foilsim_core::simulation::{AnalysisFlags, Simulation};
use std::cell::UnsafeCell;

struct State {
    sim: Simulation,
    surface: Vec<f32>,
    outline: Vec<f32>,
    particles: Vec<f32>,
    trace: Vec<f32>,
    sweep: Vec<f32>,
    grid: Vec<f32>,
}

struct Global(UnsafeCell<Option<State>>);
// The wasm module is single-threaded; this is the standard "static mut" pattern
// without the reference lint.
unsafe impl Sync for Global {}
static GLOBAL: Global = Global(UnsafeCell::new(None));

fn state() -> &'static mut State {
    unsafe {
        (*GLOBAL.0.get())
            .as_mut()
            .expect("fs_init() must be called before any other export")
    }
}

fn rebuild_surface(s: &mut State) {
    let State { sim, surface, .. } = s;
    surface.clear();
    surface.reserve(sim.surface.len() * 5);
    for p in &sim.surface {
        surface.extend_from_slice(&[
            p.x as f32,
            p.y as f32,
            p.cp as f32,
            p.v as f32,
            if p.upper { 1.0 } else { 0.0 },
        ]);
    }
}

fn rebuild_outline(s: &mut State) {
    let State { sim, outline, .. } = s;
    outline.clear();
    let g = &sim.panels.geom;
    outline.reserve(g.n() * 2);
    for i in 0..g.n() {
        outline.push(g.x[i] as f32);
        outline.push(g.y[i] as f32);
    }
}

fn rebuild_particles(s: &mut State) {
    let State { sim, particles, .. } = s;
    particles.clear();
    let n = sim.particles.len();
    particles.reserve(n * 5);
    for i in 0..n {
        particles.extend_from_slice(&[
            sim.particles.x[i] as f32,
            sim.particles.y[i] as f32,
            sim.particles.u[i] as f32,
            sim.particles.v[i] as f32,
            sim.particles.speed[i] as f32,
        ]);
    }
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

/// Create the default simulation. Must be called once before anything else.
#[no_mangle]
pub extern "C" fn fs_init() {
    let sim = Simulation::new();
    let mut st = State {
        sim,
        surface: Vec::new(),
        outline: Vec::new(),
        particles: Vec::new(),
        trace: Vec::new(),
        sweep: Vec::new(),
        grid: Vec::new(),
    };
    rebuild_surface(&mut st);
    rebuild_outline(&mut st);
    rebuild_particles(&mut st);
    unsafe {
        *GLOBAL.0.get() = Some(st);
    }
}

/// Reset all inputs to their defaults and re-solve.
#[no_mangle]
pub extern "C" fn fs_reset() {
    fs_init();
}

/// ABI version, so the JS side can refuse stale wasm files.
#[no_mangle]
pub extern "C" fn fs_version() -> u32 {
    1
}

// ---------------------------------------------------------------------------
// Inputs
// ---------------------------------------------------------------------------

pub const P_ALPHA: u32 = 0;
pub const P_SPEED: u32 = 1;
pub const P_ALTITUDE: u32 = 2;
pub const P_PLANET: u32 = 3;
pub const P_SHAPE: u32 = 4;
pub const P_CAMBER: u32 = 5;
pub const P_THICKNESS: u32 = 6;
pub const P_CHORD: u32 = 7;
pub const P_SPAN: u32 = 8;
pub const P_SPIN: u32 = 9;
pub const P_FLAGS: u32 = 10;
pub const P_CUSTOM_DENSITY: u32 = 11;

#[no_mangle]
pub extern "C" fn fs_set_param(id: u32, value: f64) {
    let cfg = &mut state().sim.config;
    match id {
        P_ALPHA => cfg.alpha_deg = value.clamp(-180.0, 180.0),
        P_SPEED => cfg.speed = value.max(0.0),
        P_ALTITUDE => cfg.altitude = value,
        P_PLANET => cfg.planet = Planet::from_id(value as i32),
        P_SHAPE => cfg.shape = ShapeKind::from_id(value as i32),
        P_CAMBER => cfg.camber = value.clamp(0.0, 0.25),
        P_THICKNESS => cfg.thickness = value.clamp(0.004, 0.5),
        P_CHORD => cfg.chord = value.max(0.05),
        P_SPAN => cfg.span = value.max(0.05),
        P_SPIN => cfg.spin_rpm = value,
        P_FLAGS => cfg.flags = AnalysisFlags::from_bits(value as u32),
        P_CUSTOM_DENSITY => cfg.custom_density = value.max(1e-6),
        _ => {}
    }
}

#[no_mangle]
pub extern "C" fn fs_get_param(id: u32) -> f64 {
    let cfg = &state().sim.config;
    match id {
        P_ALPHA => cfg.alpha_deg,
        P_SPEED => cfg.speed,
        P_ALTITUDE => cfg.altitude,
        P_PLANET => cfg.planet as i32 as f64,
        P_SHAPE => cfg.shape.id() as f64,
        P_CAMBER => cfg.camber,
        P_THICKNESS => cfg.thickness,
        P_CHORD => cfg.chord,
        P_SPAN => cfg.span,
        P_SPIN => cfg.spin_rpm,
        P_FLAGS => cfg.flags.bits() as f64,
        P_CUSTOM_DENSITY => cfg.custom_density,
        _ => f64::NAN,
    }
}

// ---------------------------------------------------------------------------
// Solving
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn fs_solve() {
    let s = state();
    s.sim.solve();
    rebuild_surface(s);
    rebuild_outline(s);
}

pub const G_CL: u32 = 0;
pub const G_CD: u32 = 1;
pub const G_LIFT: u32 = 2;
pub const G_DRAG: u32 = 3;
pub const G_RE: u32 = 4;
pub const G_LD: u32 = 5;
pub const G_MACH: u32 = 6;
pub const G_Q: u32 = 7;
pub const G_AREA: u32 = 8;
pub const G_AR: u32 = 9;
pub const G_RHO: u32 = 10;
pub const G_TEMPERATURE: u32 = 11;
pub const G_PRESSURE: u32 = 12;
pub const G_VISCOSITY: u32 = 13;
pub const G_SOUND: u32 = 14;
pub const G_CL_2D: u32 = 15;
pub const G_CD_PRESSURE: u32 = 16;
pub const G_ALPHA_STALL: u32 = 17;
pub const G_CM: u32 = 18;

#[no_mangle]
pub extern "C" fn fs_get(id: u32) -> f64 {
    let o = &state().sim.output;
    match id {
        G_CL => o.cl,
        G_CD => o.cd,
        G_LIFT => o.lift,
        G_DRAG => o.drag,
        G_RE => o.re,
        G_LD => o.ld,
        G_MACH => o.mach,
        G_Q => o.q,
        G_AREA => o.area,
        G_AR => o.aspect_ratio,
        G_RHO => o.rho,
        G_TEMPERATURE => o.temperature,
        G_PRESSURE => o.pressure,
        G_VISCOSITY => o.viscosity,
        G_SOUND => o.sound_speed,
        G_CL_2D => o.cl_2d,
        G_CD_PRESSURE => o.cd_pressure,
        G_ALPHA_STALL => o.alpha_stall,
        G_CM => o.cm,
        _ => f64::NAN,
    }
}

// ---------------------------------------------------------------------------
// Buffers
// ---------------------------------------------------------------------------

#[macro_export]
macro_rules! buffer_accessors {
    ($len:ident, $ptr:ident, $field:ident) => {
        #[no_mangle]
        pub extern "C" fn $len() -> u32 {
            state().$field.len() as u32
        }

        #[no_mangle]
        pub extern "C" fn $ptr() -> *const f32 {
            state().$field.as_ptr()
        }
    };
}

buffer_accessors!(fs_surface_len, fs_surface_ptr, surface);
buffer_accessors!(fs_outline_len, fs_outline_ptr, outline);
buffer_accessors!(fs_particles_len, fs_particles_ptr, particles);
buffer_accessors!(fs_trace_len, fs_trace_ptr, trace);
buffer_accessors!(fs_sweep_len, fs_sweep_ptr, sweep);
buffer_accessors!(fs_grid_len, fs_grid_ptr, grid);

// ---------------------------------------------------------------------------
// Flow field sampling
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn fs_field_u(x: f64, y: f64) -> f64 {
    state().sim.field.velocity(x, y).0
}

#[no_mangle]
pub extern "C" fn fs_field_v(x: f64, y: f64) -> f64 {
    state().sim.field.velocity(x, y).1
}

#[no_mangle]
pub extern "C" fn fs_inside(x: f64, y: f64) -> u32 {
    state().sim.panels.geom.contains(x, y) as u32
}

// ---------------------------------------------------------------------------
// Particles
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn fs_particles_set_count(count: u32) {
    let s = state();
    s.sim.particles.set_count((count as usize).min(20_000));
    rebuild_particles(s);
}

#[no_mangle]
pub extern "C" fn fs_particles_step(dt: f64) {
    let s = state();
    s.sim.step_particles(dt);
    rebuild_particles(s);
}

// ---------------------------------------------------------------------------
// Streamline tracing
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn fs_trace(x: f64, y: f64, steps: u32, ds: f64) -> u32 {
    let s = state();
    let pts = s
        .sim
        .trace_streamline(x, y, (steps as usize).min(5000), ds.clamp(1e-4, 0.2));
    let State { trace, .. } = s;
    trace.clear();
    trace.reserve(pts.len() * 2);
    for (px, py) in pts {
        trace.push(px as f32);
        trace.push(py as f32);
    }
    trace.len() as u32
}

// ---------------------------------------------------------------------------
// Angle-of-attack sweep (Cl / Cd curves) and pressure grid
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn fs_sweep(a0: f64, a1: f64, n: u32) -> u32 {
    let s = state();
    let res = s.sim.sweep_alpha(a0, a1, (n as usize).clamp(2, 512));
    let State { sweep, .. } = s;
    sweep.clear();
    sweep.reserve(res.len() * 3);
    for (a, cl, cd) in res {
        sweep.push(a as f32);
        sweep.push(cl as f32);
        sweep.push(cd as f32);
    }
    sweep.len() as u32
}

#[no_mangle]
pub extern "C" fn fs_grid(nx: u32, ny: u32, x0: f64, x1: f64, y0: f64, y1: f64) -> u32 {
    let s = state();
    let nx = (nx as usize).clamp(1, 512);
    let ny = (ny as usize).clamp(1, 512);
    let vals = s.sim.pressure_grid(nx, ny, (x0, x1, y0, y1));
    let State { grid, .. } = s;
    grid.clear();
    grid.extend_from_slice(&vals);
    grid.len() as u32
}
