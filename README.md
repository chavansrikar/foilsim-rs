# FoilSim-RS

A fast, dependency-free reimplementation of the classic FoilSim airfoil simulator
in Rust, with an animated web front end (Rust → WebAssembly) and a native CLI.

The fluid solver runs in Rust everywhere: natively for the CLI, and compiled to
WASM in the browser. The web UI only draws what the solver hands it, so the
heavy lifting (panel method, flow field, particle advection, streamline tracing,
polar sweeps) stays off the JavaScript main thread's math path and runs at
near-native speed.

Inspired by NASA's FoilSim (https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/foilsimstudent/).
This is an independent educational implementation, not affiliated with NASA.

## Features

**Simulation**

- 2D source/vortex **panel method** with an explicit **Kutta condition**, solved
  with LU decomposition and reused for every angle of attack (polar sweeps are cheap)
- Airfoil shapes: NACA-style cambered airfoils, ellipses, flat plates, cylinders
- **Lift, drag, L/D, Reynolds number, Mach number, dynamic pressure**, moment
  coefficient, 2D vs 3D lift
- FoilSim-style corrections you can toggle individually:
  - stall model (post-stall lift decay)
  - aspect-ratio lift correction
  - induced drag
  - Reynolds-number drag correction
  - compressibility (Prandtl–Glauert lift correction + wave drag rise)
- **Atmosphere models** for Earth (ISA up to 47 km), Mars, water (depth) and custom density
- Spinning-cylinder **Magnus lift** with Reynolds-dependent cylinder drag
- Surface pressure and velocity distributions, pressure-integrated force coefficients

**Interactive web app**

- Animated flow around the airfoil (particles advected in Rust/WASM)
- View modes: **Particles, Streamlines, Pressure heat-map, Geometry**
- The airfoil pitches smoothly around the quarter chord as you change angle of attack
- Plots: **surface Cp**, **Cl–α lift curve**, **drag polar**, with the current
  operating point marked
- Probe: click or drag anywhere in the flow to read local V, Cp and pressure
- Shape presets (symmetric, flat bottom, high camber, flat plate, ellipse, cylinder)
- Metric/Imperial units, CSV export, reset, keyboard arrow control
- Responsive dark UI, no external JS libraries

## Quick start

Requirements: Rust with the `wasm32-unknown-unknown` target.

```bash
# from the repository root
rustup target add wasm32-unknown-unknown   # once

./build-web.sh                            # builds web/foilsim.wasm
cargo run --release -p foilsim-cli -- serve --dir web --port 8080
# open http://127.0.0.1:8080
```

Any static file server works as long as `foilsim.wasm` is served with
`application/wasm` (the bundled server does this):

```bash
python3 -m http.server 8080 --directory web
```

## Native CLI

```bash
cargo run --release -p foilsim-cli -- --alpha 6 --speed 30 --altitude 1000
cargo run --release -p foilsim-cli -- --shape cylinder --spin 3000 --speed 20
cargo run --release -p foilsim-cli -- --planet mars --speed 100 --sweep
cargo run --release -p foilsim-cli -- --csv > surface.csv
```

See `foilsim --help` for all options.

## Project layout

```
foilsim-rust/
├── crates/
│   ├── foilsim-core/     # pure Rust simulation (no dependencies)
│   │   └── src/
│   │       ├── airfoil.rs     # geometry generation
│   │       ├── panel.rs       # panel method + LU solver
│   │       ├── atmosphere.rs  # Earth/Mars/water/custom
│   │       ├── field.rs       # flow field, particles, streamlines
│   │       └── simulation.rs  # high-level facade + aero corrections
│   ├── foilsim-wasm/     # C ABI exports for the browser
│   └── foilsim-cli/      # native CLI + static file server
├── web/                  # animated front end (HTML/CSS/JS + foilsim.wasm)
└── build-web.sh
```

## Physics & numerics

**Geometry.** Airfoils are generated from a NACA-style camber line and thickness
distribution (closed trailing edge), sampled with cosine spacing. The outline is
a counter-clockwise closed polygon; panel normals point outwards.

**Flow solver.** Each panel carries a constant source sheet and the body carries
one constant vortex sheet. Flow tangency at every panel midpoint gives *N*
equations; equal-and-opposite tangential velocity on the two trailing-edge panels
gives the Kutta condition, closing an (N+1)×(N+1) system for the *N* source
strengths and the vortex strength. The influence coefficients use the classic
analytic source/vortex panel formulas (atan2/log). The matrix depends only on
geometry, so it is LU-factorised once and reused for every angle of attack.

Surface velocities are evaluated just outside the surface, giving Cp = 1 − V²,
and forces by integrating −Cp·n around the body. The field velocity is evaluated
from the same source/vortex strengths at any point, which drives the particle
animation, the probe and streamline tracing.

**Engineering corrections** are applied on top of the inviscid result: a stall
break at ~12° (modulated by camber), finite-wing lift slope `AR/(AR+2)`,
induced drag `Cl²/(π·AR·e)`, a Reynolds/Cl-dependent profile drag, and
Prandtl–Glauert compressibility. The Magnus lift of a spinning cylinder is
`min(2π·ωR/V, 4)` with experimental cylinder drag.

**Atmosphere.** Earth uses the International Standard Atmosphere (troposphere,
stratosphere and above), with Sutherland viscosity. Mars is an exponential CO₂
atmosphere; water uses constant density with depth pressure.

## WASM ABI

No wasm-bindgen: `foilsim-wasm` exports plain C functions and the module's linear
memory. Inputs go through `fs_set_param(id, value)`, results come back via
`fs_get(id)` or typed-array views over pointers (`fs_surface_ptr`, `fs_particles_ptr`,
`fs_sweep_ptr`, ...). See the doc comments in `crates/foilsim-wasm/src/lib.rs` for
the buffer layouts.

## Tests

```bash
cargo test
```

The core is covered by unit tests for the atmosphere, geometry generation, the LU
solver, lift slope and Kutta–Joukowski consistency, camber lift, symmetry, stall
behaviour, particle containment, and more.

## Performance notes

- One LU factorisation per geometry; each angle of attack is just a back-substitution.
- The browser module is ~70 KB of WASM; the solver runs in a few milliseconds per configuration.
- Particles are advected inside WASM in one call per frame, then drawn in batched colour buckets on a Canvas 2D surface.

## License

Educational project. Use freely; attribution appreciated.
