// sim.js -- loads foilsim.wasm and wraps the raw ABI in a typed API.
// No wasm-bindgen: we read results straight out of the module's memory.

export const P = Object.freeze({
  ALPHA: 0, SPEED: 1, ALTITUDE: 2, PLANET: 3, SHAPE: 4, CAMBER: 5,
  THICKNESS: 6, CHORD: 7, SPAN: 8, SPIN: 9, FLAGS: 10, DENSITY: 11,
});

export const G = Object.freeze({
  CL: 0, CD: 1, LIFT: 2, DRAG: 3, RE: 4, LD: 5, MACH: 6, Q: 7, AREA: 8, AR: 9,
  RHO: 10, TEMPERATURE: 11, PRESSURE: 12, VISCOSITY: 13, SOUND: 14,
  CL2D: 15, CDP: 16, ALPHA_STALL: 17, CM: 18,
});

export const FLAG = Object.freeze({
  STALL: 1, ASPECT: 2, INDUCED: 4, REYNOLDS: 8, COMPRESSIBILITY: 16,
});

const ABI_VERSION = 1;

export async function loadSim(url = "foilsim.wasm") {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`could not load ${url}: HTTP ${res.status} (serve the web/ folder over http)`);
  }
  const bytes = await res.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes, {});
  return new Sim(instance);
}

class Sim {
  constructor(instance) {
    this.e = instance.exports;
    if (typeof this.e.fs_version !== "function" || this.e.fs_version() !== ABI_VERSION) {
      throw new Error("foilsim.wasm ABI mismatch -- rebuild the wasm module");
    }
    if (!this.e.memory) throw new Error("foilsim.wasm does not export memory");
    this.e.fs_init();
    this._buf = null;
    this.f32 = null;
    this.sync();
  }

  // Re-create the typed-array view if wasm memory grew.
  sync() {
    const buf = this.e.memory.buffer;
    if (buf !== this._buf) {
      this._buf = buf;
      this.f32 = new Float32Array(buf);
    }
  }

  read(ptr, len) {
    this.sync();
    const start = ptr / 4;
    return this.f32.slice(start, start + len);
  }

  // ---- inputs -----------------------------------------------------------
  set(id, value) { this.e.fs_set_param(id, value); }
  getParam(id) { return this.e.fs_get_param(id); }
  reset() { this.e.fs_reset(); }

  // ---- solve / scalars --------------------------------------------------
  solve() { this.e.fs_solve(); }
  out(id) { return this.e.fs_get(id); }

  // ---- buffers ----------------------------------------------------------
  surface() { return this.read(this.e.fs_surface_ptr(), this.e.fs_surface_len()); }
  outline() { return this.read(this.e.fs_outline_ptr(), this.e.fs_outline_len()); }
  particles() { return this.read(this.e.fs_particles_ptr(), this.e.fs_particles_len()); }

  // ---- flow field -------------------------------------------------------
  field(x, y) { return [this.e.fs_field_u(x, y), this.e.fs_field_v(x, y)]; }
  inside(x, y) { return !!this.e.fs_inside(x, y); }

  // ---- animation --------------------------------------------------------
  setParticleCount(n) { this.e.fs_particles_set_count(n); }
  stepParticles(dt) { this.e.fs_particles_step(dt); }

  // ---- on-demand computations ------------------------------------------
  trace(x, y, steps = 500, ds = 0.012) {
    const len = this.e.fs_trace(x, y, steps, ds);
    return this.read(this.e.fs_trace_ptr(), len);
  }
  sweep(a0, a1, n) {
    const len = this.e.fs_sweep(a0, a1, n);
    return this.read(this.e.fs_sweep_ptr(), len);
  }
  grid(nx, ny, rect) {
    const len = this.e.fs_grid(nx, ny, rect.x0, rect.x1, rect.y0, rect.y1);
    return this.read(this.e.fs_grid_ptr(), len);
  }
}
