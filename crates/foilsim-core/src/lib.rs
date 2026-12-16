//! # FoilSim-RS
//!
//! A fast, dependency-free aerodynamics simulation core for 2D airfoils and
//! wings, inspired by NASA's FoilSim. It provides:
//!
//! * airfoil geometry generation (NACA-style, ellipse, flat plate, cylinder),
//! * a source/vortex panel-method potential-flow solver with a Kutta condition,
//! * lift/drag/stall/aspect-ratio/Reynolds/compressibility corrections,
//! * Earth/Mars/water/custom atmosphere models,
//! * a flow field with particle advection and streamline tracing,
//! * a high-level [`simulation::Simulation`] facade used by the web (WASM)
//!   and CLI front ends.

pub mod airfoil;
pub mod atmosphere;
pub mod field;
pub mod panel;
pub mod simulation;

pub use airfoil::{generate, Geometry, ShapeKind};
pub use atmosphere::{atmosphere, Atmosphere, Planet};
pub use field::{FlowField, ParticleSystem};
pub use panel::{Lu, PanelSolution, Paneled};
pub use simulation::{AnalysisFlags, SimConfig, SimOutput, Simulation, SurfacePoint};
