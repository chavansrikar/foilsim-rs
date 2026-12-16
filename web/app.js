// app.js -- UI, canvas rendering and animation for FoilSim-RS.
import { loadSim, P, G, FLAG } from "./sim.js";

const sim = await loadSim();

// Surface runtime errors instead of failing silently.
const debugLines = [];
function reportError(msg) {
  debugLines.push(String(msg));
  const el = document.getElementById("status-line");
  if (el) el.textContent = `error: ${debugLines[debugLines.length - 1]}`;
  console.error(msg);
}
window.addEventListener("error", (ev) => reportError(`${ev.message} (${ev.filename}:${ev.lineno})`));
window.addEventListener("unhandledrejection", (ev) => reportError(ev.reason?.stack || ev.reason));


/* ------------------------------------------------------------------ utils */
const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => [...document.querySelectorAll(sel)];
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const lerp = (a, b, t) => a + (b - a) * t;
const deg = (r) => (r * 180) / Math.PI;
const rad = (d) => (d * Math.PI) / 180;

const state = {
  units: "si",
  view: "particles",
  plot: "cp",
  tab: "shape",
  probe: null,
  lastSolve: 0,
};

const derived = {
  surface: null,
  outline: null,
  streamlines: null,
  streamlinesStale: true,
  pressure: null,
  sweep: null,
};

let particleData = new Float32Array(0);

/* ------------------------------------------------------------------ units */
const isSI = () => state.units === "si";
const U = {
  force: (v) => (isSI() ? `${fmt(v, 0)} N` : `${fmt(v * 0.224809, 1)} lbf`),
  forceU: () => (isSI() ? "N" : "lbf"),
  speed: (v) => (isSI() ? `${fmt(v, 0)} m/s` : `${fmt(v * 2.236936, 0)} mph`),
  speedVal: (v) => (isSI() ? v : v * 2.236936),
  speedU: () => (isSI() ? "m/s" : "mph"),
  len: (v) => (isSI() ? `${fmt(v, 2)} m` : `${fmt(v * 3.28084, 2)} ft`),
  alt: (v) => (isSI() ? `${fmt(v, 0)} m` : `${fmt(v * 3.28084, 0)} ft`),
};

function fmt(v, d = 2) {
  if (!Number.isFinite(v)) return "–";
  if (v !== 0 && (Math.abs(v) >= 1e5 || Math.abs(v) < 1e-3)) return v.toExponential(Math.min(d, 2));
  return v.toFixed(d);
}

function clamp01(v) {
  return clamp(v, 0, 1);
}

/* --------------------------------------------------------------- controls */
const alphaSlider = $("#alpha");
const speedSlider = $("#speed");
const shapeSelect = $("#shape");
const planetSelect = $("#planet");
const spinCtl = $("#spin-ctl");
const camberCtl = $("#camber-ctl");
const thicknessCtl = $("#thickness-ctl");

const SLIDERS = [
  { id: "alpha", param: P.ALPHA, to: (v) => v, label: (v) => `${v.toFixed(1)}°` },
  { id: "camber", param: P.CAMBER, to: (v) => v / 100, label: (v) => `${v.toFixed(1)}%` },
  { id: "thickness", param: P.THICKNESS, to: (v) => v / 100, label: (v) => `${v.toFixed(1)}%` },
  { id: "speed", param: P.SPEED, to: (v) => v, label: (v) => U.speed(v) },
  { id: "altitude", param: P.ALTITUDE, to: (v) => v, label: (v) => U.alt(v) },
  { id: "chord", param: P.CHORD, to: (v) => v, label: (v) => U.len(v) },
  { id: "span", param: P.SPAN, to: (v) => v, label: (v) => U.len(v) },
  { id: "spin", param: P.SPIN, to: (v) => v, label: (v) => `${v.toFixed(0)} rpm` },
];

for (const s of SLIDERS) {
  const input = document.getElementById(s.id);
  const out = document.getElementById(`${s.id}-out`);
  s.el = input;
  s.out = out;
  input.addEventListener("input", () => {
    out.textContent = s.label(parseFloat(input.value));
    sim.set(s.param, s.to(parseFloat(input.value)));
    scheduleSolve();
  });
}

$("#shape").addEventListener("change", () => {
  sim.set(P.SHAPE, parseInt(shapeSelect.value, 10));
  updateShapeControls();
  scheduleSolve();
});

$("#planet").addEventListener("change", () => {
  sim.set(P.PLANET, parseInt(planetSelect.value, 10));
  scheduleSolve();
});

const FLAG_INPUTS = [
  ["flag-stall", FLAG.STALL],
  ["flag-aspect", FLAG.ASPECT],
  ["flag-induced", FLAG.INDUCED],
  ["flag-reynolds", FLAG.REYNOLDS],
  ["flag-compress", FLAG.COMPRESSIBILITY],
];

function currentFlags() {
  let bits = 0;
  for (const [id, flag] of FLAG_INPUTS) if (document.getElementById(id).checked) bits |= flag;
  return bits;
}

for (const [id] of FLAG_INPUTS) {
  document.getElementById(id).addEventListener("change", () => {
    sim.set(P.FLAGS, currentFlags());
    scheduleSolve();
  });
}

const PRESETS = {
  symmetric: { shape: 0, camber: 0, thickness: 12, alpha: 0 },
  "flat-bottom": { shape: 0, camber: 3, thickness: 12, alpha: 4 },
  cambered: { shape: 0, camber: 8, thickness: 12, alpha: 6 },
  flat: { shape: 2, camber: 0, thickness: 2, alpha: 6 },
  ellipse: { shape: 1, camber: 0, thickness: 20, alpha: 0 },
  cylinder: { shape: 3, camber: 0, thickness: 100, alpha: 0 },
};

for (const btn of $$("#shape-presets button")) {
  btn.addEventListener("click", () => {
    const p = PRESETS[btn.dataset.preset];
    if (!p) return;
    shapeSelect.value = String(p.shape);
    setSlider("camber", p.camber);
    setSlider("thickness", Math.min(30, p.thickness));
    setSlider("alpha", p.alpha);
    sim.set(P.SHAPE, p.shape);
    sim.set(P.CAMBER, p.camber / 100);
    sim.set(P.THICKNESS, Math.min(0.3, p.thickness / 100));
    sim.set(P.ALPHA, p.alpha);
    updateShapeControls();
    scheduleSolve();
  });
}

function setSlider(id, value) {
  const input = document.getElementById(id);
  input.value = String(value);
  const s = SLIDERS.find((x) => x.id === id);
  if (s) s.out.textContent = s.label(parseFloat(input.value));
}

function updateShapeControls() {
  const shape = parseInt(shapeSelect.value, 10);
  camberCtl.hidden = shape !== 0;
  thicknessCtl.hidden = shape === 3;
  spinCtl.hidden = shape !== 3;
}

/* tabs */
for (const btn of $$("#control-tabs button")) {
  btn.addEventListener("click", () => {
    state.tab = btn.dataset.tab;
    $$("#control-tabs button").forEach((b) => b.classList.toggle("active", b === btn));
    $$(".tab-body").forEach((p) => (p.hidden = p.dataset.panel !== state.tab));
  });
}
for (const btn of $$("#view-modes button")) {
  btn.addEventListener("click", () => {
    state.view = btn.dataset.view;
    $$("#view-modes button").forEach((b) => b.classList.toggle("active", b === btn));
  });
}
for (const btn of $$("#plot-modes button")) {
  btn.addEventListener("click", () => {
    state.plot = btn.dataset.plot;
    $$("#plot-modes button").forEach((b) => b.classList.toggle("active", b === btn));
    $("#plot-note").textContent =
      state.plot === "cp" ? "upper vs lower surface" : state.plot === "cl" ? "lift curve" : "Cl vs Cd";
    drawPlot();
  });
}
for (const btn of $$("#unit-toggle button")) {
  btn.addEventListener("click", () => {
    state.units = btn.dataset.units;
    $$("#unit-toggle button").forEach((b) => b.classList.toggle("active", b === btn));
    refreshUnitLabels();
    refreshReadouts();
    drawPlot();
  });
}

$("#reset").addEventListener("click", () => {
  sim.e.fs_reset();
  syncControlsFromSim();
  scheduleSolve();
});

function syncControlsFromSim() {
  for (const s of SLIDERS) {
    const raw = sim.getParam(s.param);
    // invert the slider mapping for the percent sliders
    const shown = s.id === "camber" || s.id === "thickness" ? raw * 100 : raw;
    s.el.value = String(shown);
    s.out.textContent = s.label(parseFloat(s.el.value));
  }
  shapeSelect.value = String(sim.getParam(P.SHAPE));
  planetSelect.value = String(sim.getParam(P.PLANET));
  const flags = sim.getParam(P.FLAGS);
  for (const [id, flag] of FLAG_INPUTS) document.getElementById(id).checked = (flags & flag) !== 0;
  updateShapeControls();
}

function refreshUnitLabels() {
  for (const s of SLIDERS) s.out.textContent = s.label(parseFloat(s.el.value));
}

/* --------------------------------------------------------------- solving */
let queued = false;

function scheduleSolve() {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    solveNow();
  });
}

function solveNow() {
  const t0 = performance.now();
  sim.solve();
  const ms = performance.now() - t0;
  state.lastSolve = performance.now();
  derived.surface = sim.surface();
  derived.outline = sim.outline();
  derived.streamlinesStale = true;
  derived.pressure = null;
  derived.sweep = null;
  $("#status-line").textContent = `solved in ${ms.toFixed(1)} ms`;
  refreshReadouts();
  updateProbeChip();
  drawPlot();
}

/* -------------------------------------------------------------- readouts */
function refreshReadouts() {
  const cl = sim.out(G.CL);
  const cd = sim.out(G.CD);
  const lift = sim.out(G.LIFT);
  const drag = sim.out(G.DRAG);
  const ld = sim.out(G.LD);
  const re = sim.out(G.RE);
  const mach = sim.out(G.MACH);
  const cm = sim.out(G.CM);
  const cl2d = sim.out(G.CL2D);
  const stall = sim.out(G.ALPHA_STALL);

  $("#out-cl").textContent = fmt(cl, 3);
  $("#out-cd").textContent = fmt(cd, 4);
  $("#out-lift").textContent = U.force(lift);
  $("#out-drag").textContent = U.force(drag);
  $("#out-ld").textContent = fmt(ld, 1);
  $("#out-re").textContent = re > 0 ? re.toExponential(2) : "–";
  $("#out-mach").textContent = fmt(mach, 3);
  $("#out-cm").textContent = fmt(cm, 3);
  $("#out-cl2d").textContent = fmt(cl2d, 3);
  $("#out-stall").textContent = `${stall.toFixed(1)}°`;
  $("#out-stall-size").textContent = `${stall.toFixed(1)}°`;
  $("#out-re-size").textContent = re > 0 ? re.toExponential(2) : "–";
  $("#out-area").textContent = `${fmt(sim.out(G.AREA), 1)} m²`;
  $("#out-ar").textContent = fmt(sim.out(G.AR), 2);
  $("#alpha-badge").textContent = `${parseFloat(alphaSlider.value).toFixed(1)}°`;

  $("#gauge-lift").style.width = `${clamp01(Math.abs(cl) / 2.6) * 100}%`;
  $("#gauge-drag").style.width = `${clamp01(Math.abs(cd) / 0.6) * 100}%`;

  $("#atm-rho").textContent = `${fmt(sim.out(G.RHO), 3)} kg/m³`;
  $("#atm-temp").textContent = `${fmt(sim.out(G.TEMPERATURE), 1)} K`;
  $("#atm-press").textContent = `${fmt(sim.out(G.PRESSURE) / 1000, 1)} kPa`;
  $("#atm-mu").textContent = `${sim.out(G.VISCOSITY).toExponential(2)} Pa·s`;
  $("#atm-sound").textContent = `${fmt(sim.out(G.SOUND), 0)} m/s`;
  $("#atm-q").textContent = `${fmt(sim.out(G.Q), 0)} Pa`;
}

/* ---------------------------------------------------------------- probe */
const probeChip = $("#probe-chip");

function updateProbeChip() {
  if (!state.probe) {
    probeChip.hidden = true;
    return;
  }
  const { x, y } = state.probe;
  const [u, v] = sim.field(x, y);
  const speedRatio = Math.hypot(u, v);
  const cp = 1 - speedRatio * speedRatio;
  const q = sim.out(G.Q);
  const p = sim.out(G.PRESSURE) + cp * q;
  const vMs = speedRatio * parseFloat(speedSlider.value);
  probeChip.hidden = false;
  probeChip.innerHTML =
    `x/c ${x.toFixed(2)} · y/c ${y.toFixed(2)}<br>` +
    `V ${U.speedVal(vMs).toFixed(1)} ${U.speedU()} (${speedRatio.toFixed(2)} V∞) · Cp ${cp.toFixed(2)}<br>` +
    `p ${(p / 1000).toFixed(2)} kPa`;
}

/* ------------------------------------------------------------ stage view */
const stage = $("#stage");
const sctx = stage.getContext("2d");
let SW = 0;
let SH = 0;
let DPR = 1;

const view = { scale: 240, cx: 0.35, cy: 0.0, alpha: 0 };

function resizeStage() {
  const wrap = stage.parentElement;
  const rect = wrap.getBoundingClientRect();
  DPR = Math.min(window.devicePixelRatio || 1, 2);
  SW = Math.max(10, rect.width);
  SH = Math.max(10, rect.height);
  stage.width = Math.round(SW * DPR);
  stage.height = Math.round(SH * DPR);
  sctx.setTransform(DPR, 0, 0, DPR, 0, 0);
  view.scale = Math.min(SW / 3.05, SH / 1.75);
}

// World -> screen with the scene rotated so the freestream appears horizontal.
function toScreen(x, y) {
  const dx = x - 0.25;
  const dy = y;
  const ca = Math.cos(view.alpha);
  const sa = Math.sin(view.alpha);
  const rx = 0.25 + dx * ca - dy * sa;
  const ry = dx * sa + dy * ca;
  return [SW / 2 + (rx - view.cx) * view.scale, SH / 2 - (ry - view.cy) * view.scale];
}

function fromScreen(sx, sy) {
  const rx = (sx - SW / 2) / view.scale + view.cx;
  const ry = -(sy - SH / 2) / view.scale + view.cy;
  const dx = rx - 0.25;
  const dy = ry;
  const ca = Math.cos(-view.alpha);
  const sa = Math.sin(-view.alpha);
  return [0.25 + dx * ca - dy * sa, dx * sa + dy * ca];
}

function speedColor(s, a = 0.85) {
  const t = clamp01(s / 1.7);
  const hue = 200 - 160 * t;
  return `hsla(${hue}, 95%, ${55 + 10 * t}%, ${a})`;
}

function cpRGB(cp) {
  const t = clamp(cp, -2.5, 1);
  if (t < 0) {
    const k = clamp01(-t / 2.5);
    return [
      Math.round(lerp(120, 32, k)),
      Math.round(lerp(205, 132, k)),
      Math.round(lerp(255, 240, k)),
    ];
  }
  const k = clamp01(t);
  return [Math.round(lerp(255, 214, k)), Math.round(lerp(190, 72, k)), Math.round(lerp(120, 48, k))];
}

function cpColor(cp, a = 0.85) {
  const [r, g, b] = cpRGB(cp);
  return `rgba(${r},${g},${b},${a})`;
}

function drawStage(time) {
  sctx.clearRect(0, 0, SW, SH);

  // backdrop
  const bg = sctx.createRadialGradient(SW * 0.5, SH * 0.45, 20, SW * 0.5, SH * 0.45, Math.max(SW, SH) * 0.75);
  bg.addColorStop(0, "#0b1728");
  bg.addColorStop(1, "#050a12");
  sctx.fillStyle = bg;
  sctx.fillRect(0, 0, SW, SH);

  drawGrid();

  if (state.view === "pressure") drawPressureField(time);
  drawAirfoil(state.view === "pressure");

  if (state.view === "particles") drawParticles();
  else if (state.view === "streamlines") drawStreamlines(time);
  else if (state.view === "geometry") drawGeometryAnnotations();

  drawFlowArrow();
  drawProbe();
}

function drawGrid() {
  sctx.save();
  sctx.strokeStyle = "rgba(110, 150, 205, 0.08)";
  sctx.lineWidth = 1;
  const step = 0.1;
  for (let x = -2; x <= 3; x += step) {
    const [sx] = toScreen(x, 0);
    if (sx < 0 || sx > SW) continue;
    sctx.beginPath();
    sctx.moveTo(sx, 0);
    sctx.lineTo(sx, SH);
    sctx.stroke();
  }
  for (let y = -1.2; y <= 1.2; y += step) {
    const [, sy] = toScreen(0, y);
    if (sy < 0 || sy > SH) continue;
    sctx.beginPath();
    sctx.moveTo(0, sy);
    sctx.lineTo(SW, sy);
    sctx.stroke();
  }
  sctx.restore();
}

function airfoilPath(ctx) {
  const o = derived.outline;
  if (!o || o.length < 6) return;
  ctx.beginPath();
  for (let i = 0; i < o.length; i += 2) {
    const [x, y] = toScreen(o[i], o[i + 1]);
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
}

function drawAirfoil(tinted) {
  if (!derived.outline) return;
  airfoilPath(sctx);
  const g = sctx.createLinearGradient(0, SH / 2 - 120, 0, SH / 2 + 120);
  g.addColorStop(0, "#e7f7ff");
  g.addColorStop(0.45, "#a9bdd4");
  g.addColorStop(1, "#5a708c");
  sctx.fillStyle = g;
  sctx.fill();
  sctx.strokeStyle = "rgba(190, 235, 255, 0.85)";
  sctx.lineWidth = 1.3;
  sctx.stroke();

  if (tinted && derived.surface) {
    const o = derived.outline;
    const s = derived.surface;
    const m = o.length / 2;
    sctx.save();
    sctx.lineWidth = 5;
    sctx.lineCap = "round";
    for (let i = 0; i < m; i++) {
      const [x1, y1] = toScreen(o[i * 2], o[i * 2 + 1]);
      const ni = ((i + 1) % m) * 2;
      const [x2, y2] = toScreen(o[ni], o[ni + 1]);
      sctx.strokeStyle = cpColor(s[i * 5 + 2], 0.55);
      sctx.beginPath();
      sctx.moveTo(x1, y1);
      sctx.lineTo(x2, y2);
      sctx.stroke();
    }
    sctx.restore();
  }
}

function drawParticles() {
  const data = particleData;
  if (!data || data.length === 0) return;
  const stride = 5;
  const buckets = new Map();
  const k = 0.045;
  for (let i = 0; i < data.length; i += stride) {
    const x = data[i];
    const y = data[i + 1];
    const u = data[i + 2];
    const v = data[i + 3];
    const sp = data[i + 4];
    const b = clamp(Math.round(sp / 0.16), 0, 11);
    let arr = buckets.get(b);
    if (!arr) buckets.set(b, (arr = []));
    const [sx, sy] = toScreen(x, y);
    const [ex, ey] = toScreen(x + u * k, y + v * k);
    arr.push(sx, sy, ex, ey);
  }
  sctx.save();
  sctx.globalCompositeOperation = "lighter";
  sctx.lineCap = "round";
  for (const [b, arr] of buckets) {
    sctx.strokeStyle = speedColor(b * 0.16, 0.8);
    sctx.lineWidth = 1.0 + b * 0.07;
    sctx.beginPath();
    for (let i = 0; i < arr.length; i += 4) {
      sctx.moveTo(arr[i], arr[i + 1]);
      sctx.lineTo(arr[i + 2], arr[i + 3]);
    }
    sctx.stroke();
  }
  sctx.restore();
}

function computeStreamlines() {
  const lines = [];
  const count = 24;
  for (let i = 0; i < count; i++) {
    const y = -0.78 + (i * 1.56) / (count - 1);
    lines.push(sim.trace(-1.6, y, 420, 0.016));
  }
  return lines;
}

function drawStreamlines(time) {
  if (derived.streamlinesStale && performance.now() - state.lastSolve > 120) {
    derived.streamlines = computeStreamlines();
    derived.streamlinesStale = false;
  }
  if (!derived.streamlines) return;
  sctx.save();
  sctx.lineCap = "round";
  const dash = [5, 7];
  sctx.setLineDash(dash);
  sctx.lineDashOffset = -time * 30;
  for (const line of derived.streamlines) {
    if (line.length < 4) continue;
    sctx.beginPath();
    for (let i = 0; i < line.length; i += 2) {
      const [x, y] = toScreen(line[i], line[i + 1]);
      if (i === 0) sctx.moveTo(x, y);
      else sctx.lineTo(x, y);
    }
    sctx.strokeStyle = "rgba(90, 200, 250, 0.38)";
    sctx.lineWidth = 1.15;
    sctx.stroke();
  }
  sctx.restore();
}

function computePressureImage() {
  const nx = 150;
  const ny = 84;
  const rect = { x0: -1.7, x1: 2.5, y0: -0.95, y1: 0.95 };
  const vals = sim.grid(nx, ny, rect);
  const off = document.createElement("canvas");
  off.width = nx;
  off.height = ny;
  const ictx = off.getContext("2d");
  const img = ictx.createImageData(nx, ny);
  for (let r = 0; r < ny; r++) {
    const j = ny - 1 - r; // image top row = world top
    for (let c = 0; c < nx; c++) {
      const cp = vals[j * nx + c];
      const [rr, gg, bb] = cpRGB(cp);
      const k = (r * nx + c) * 4;
      img.data[k] = rr;
      img.data[k + 1] = gg;
      img.data[k + 2] = bb;
      img.data[k + 3] = 165;
    }
  }
  ictx.putImageData(img, 0, 0);
  return { canvas: off, rect };
}

function drawPressureField() {
  if (!derived.pressure) derived.pressure = computePressureImage();
  const { canvas: off, rect } = derived.pressure;
  sctx.save();
  sctx.translate(SW / 2, SH / 2);
  sctx.scale(view.scale, -view.scale);
  sctx.translate(-view.cx, -view.cy);
  sctx.translate(0.25, 0);
  sctx.rotate(view.alpha);
  sctx.translate(-0.25, 0);
  sctx.translate(rect.x0, rect.y1);
  sctx.scale((rect.x1 - rect.x0) / off.width, -(rect.y1 - rect.y0) / off.height);
  sctx.imageSmoothingEnabled = true;
  sctx.drawImage(off, 0, 0);
  sctx.restore();
}

function drawGeometryAnnotations() {
  sctx.save();
  sctx.setLineDash([4, 5]);
  sctx.strokeStyle = "rgba(255, 159, 67, 0.85)";
  sctx.lineWidth = 1.2;
  const [ax, ay] = toScreen(0, 0);
  const [bx, by] = toScreen(1, 0);
  sctx.beginPath();
  sctx.moveTo(ax, ay);
  sctx.lineTo(bx, by);
  sctx.stroke();
  sctx.setLineDash([]);
  sctx.fillStyle = "rgba(255, 159, 67, 0.95)";
  sctx.beginPath();
  sctx.arc(bx, by, 3.2, 0, Math.PI * 2);
  sctx.fill();
  sctx.font = "600 11px ui-monospace, Menlo, monospace";
  sctx.fillStyle = "rgba(255, 159, 67, 0.95)";
  sctx.fillText("chord", (ax + bx) / 2 + 6, (ay + by) / 2 - 7);
  sctx.restore();
}

function drawFlowArrow() {
  sctx.save();
  sctx.strokeStyle = "rgba(140, 200, 240, 0.55)";
  sctx.fillStyle = "rgba(140, 200, 240, 0.55)";
  sctx.lineWidth = 1.4;
  const x = 18;
  const y = SH - 22;
  sctx.beginPath();
  sctx.moveTo(x, y);
  sctx.lineTo(x + 44, y);
  sctx.stroke();
  sctx.beginPath();
  sctx.moveTo(x + 44, y);
  sctx.lineTo(x + 36, y - 4);
  sctx.lineTo(x + 36, y + 4);
  sctx.closePath();
  sctx.fill();
  sctx.font = "600 10px ui-monospace, Menlo, monospace";
  sctx.fillText("V∞", x + 46, y + 4);
  sctx.restore();
}

function drawProbe() {
  if (!state.probe) return;
  const [x, y] = toScreen(state.probe.x, state.probe.y);
  sctx.save();
  sctx.strokeStyle = "rgba(230, 120, 255, 0.9)";
  sctx.fillStyle = "rgba(230, 120, 255, 0.9)";
  sctx.lineWidth = 1.1;
  sctx.beginPath();
  sctx.arc(x, y, 4, 0, Math.PI * 2);
  sctx.stroke();
  sctx.beginPath();
  sctx.moveTo(x - 9, y);
  sctx.lineTo(x - 5, y);
  sctx.moveTo(x + 5, y);
  sctx.lineTo(x + 9, y);
  sctx.moveTo(x, y - 9);
  sctx.lineTo(x, y - 5);
  sctx.moveTo(x, y + 5);
  sctx.lineTo(x, y + 9);
  sctx.stroke();
  sctx.restore();
}

/* --------------------------------------------------------------- probing */
function setProbe(ev) {
  const rect = stage.getBoundingClientRect();
  const sx = ev.clientX - rect.left;
  const sy = ev.clientY - rect.top;
  const [x, y] = fromScreen(sx, sy);
  state.probe = { x, y };
  $("#stage-hint").style.opacity = "0";
  updateProbeChip();
}

let dragging = false;
stage.addEventListener("pointerdown", (ev) => {
  dragging = true;
  try {
    stage.setPointerCapture(ev.pointerId);
  } catch {
    /* synthetic events have no active pointer */
  }
  setProbe(ev);
});
stage.addEventListener("pointermove", (ev) => {
  if (dragging) setProbe(ev);
});
stage.addEventListener("pointerup", () => (dragging = false));
stage.addEventListener("pointercancel", () => (dragging = false));

/* ------------------------------------------------------------------ plots */
const plotCanvas = $("#plot");
const pctx = plotCanvas.getContext("2d");
let PW = 0;
let PH = 0;

function resizePlot() {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const rect = plotCanvas.getBoundingClientRect();
  PW = Math.max(10, rect.width);
  PH = Math.max(10, rect.height);
  plotCanvas.width = Math.round(PW * dpr);
  plotCanvas.height = Math.round(PH * dpr);
  pctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}

function drawPlot() {
  if (!PW || !PH) resizePlot();
  if (state.plot === "cp") drawCpPlot();
  else drawSweepPlot(state.plot === "polar");
}

function plotFrame(title, xLabel, yLabel) {
  const pad = { l: 46, r: 16, t: 30, b: 30 };
  pctx.clearRect(0, 0, PW, PH);
  pctx.font = "600 10.5px ui-monospace, Menlo, monospace";
  pctx.fillStyle = "rgba(180, 205, 235, 0.8)";
  pctx.fillText(title, pad.l, 18);
  pctx.fillStyle = "rgba(142, 160, 187, 0.9)";
  pctx.fillText(xLabel, PW - pad.r - pctx.measureText(xLabel).width, PH - 8);
  pctx.save();
  pctx.translate(12, pad.t + 40);
  pctx.rotate(-Math.PI / 2);
  pctx.fillText(yLabel, 0, 0);
  pctx.restore();
  return { pad, w: PW - pad.l - pad.r, h: PH - pad.t - pad.b };
}

function plotGrid(frame, xMin, xMax, yMin, yMax) {
  const { pad, w, h } = frame;
  pctx.strokeStyle = "rgba(110, 150, 205, 0.1)";
  pctx.lineWidth = 1;
  pctx.font = "10px ui-monospace, Menlo, monospace";
  pctx.fillStyle = "rgba(142, 160, 187, 0.8)";
  for (let i = 0; i <= 4; i++) {
    const y = pad.t + (h * i) / 4;
    pctx.beginPath();
    pctx.moveTo(pad.l, y);
    pctx.lineTo(pad.l + w, y);
    pctx.stroke();
    const val = yMax + ((yMin - yMax) * i) / 4;
    pctx.fillText(fmtShort(val), pad.l - 6 - pctx.measureText(fmtShort(val)).width, y + 3);
  }
  for (let i = 0; i <= 4; i++) {
    const x = pad.l + (w * i) / 4;
    pctx.beginPath();
    pctx.moveTo(x, pad.t);
    pctx.lineTo(x, pad.t + h);
    pctx.stroke();
    const val = xMin + ((xMax - xMin) * i) / 4;
    const txt = fmtShort(val);
    const tw = pctx.measureText(txt).width;
    const tx = Math.min(pad.l + w - tw, Math.max(pad.l, x - tw / 2));
    pctx.fillText(txt, tx, pad.t + h + 14);
  }
}

function fmtShort(v) {
  if (Math.abs(v) >= 100) return v.toFixed(0);
  if (Math.abs(v) >= 1) return v.toFixed(1);
  return v.toFixed(2);
}

function sx(x, xMin, xMax, frame) {
  return frame.pad.l + ((x - xMin) / (xMax - xMin || 1)) * frame.w;
}
function sy(y, yMin, yMax, frame) {
  return frame.pad.t + ((yMax - y) / (yMax - yMin || 1)) * frame.h;
}

function drawCpPlot() {
  const s = derived.surface;
  const frame = plotFrame("Pressure coefficient Cp(x/c)", "x / c", "Cp");
  if (!s) return;
  const up = [];
  const lo = [];
  for (let i = 0; i < s.length; i += 5) {
    const x = s[i];
    const cp = s[i + 2];
    (s[i + 4] > 0.5 ? up : lo).push([x, cp]);
  }
  up.sort((a, b) => a[0] - b[0]);
  lo.sort((a, b) => a[0] - b[0]);
  let min = 0;
  let max = 0;
  for (const [, c] of up.concat(lo)) {
    min = Math.min(min, c);
    max = Math.max(max, c);
  }
  const padY = (max - min) * 0.12 + 0.05;
  const yMin = min - padY;
  const yMax = max + padY;
  plotGrid(frame, 0, 1, yMin, yMax);

  // zero line
  pctx.strokeStyle = "rgba(52, 211, 153, 0.5)";
  pctx.setLineDash([4, 4]);
  pctx.beginPath();
  pctx.moveTo(frame.pad.l, sy(0, yMin, yMax, frame));
  pctx.lineTo(frame.pad.l + frame.w, sy(0, yMin, yMax, frame));
  pctx.stroke();
  pctx.setLineDash([]);

  const curve = (pts, color) => {
    if (pts.length < 2) return;
    pctx.beginPath();
    for (let i = 0; i < pts.length; i++) {
      const px = sx(pts[i][0], 0, 1, frame);
      const py = sy(pts[i][1], yMin, yMax, frame);
      if (i === 0) pctx.moveTo(px, py);
      else pctx.lineTo(px, py);
    }
    pctx.strokeStyle = color;
    pctx.lineWidth = 1.8;
    pctx.shadowColor = color;
    pctx.shadowBlur = 8;
    pctx.stroke();
    pctx.shadowBlur = 0;
  };
  curve(up, "#5ac8fa");
  curve(lo, "#ff9f43");

  pctx.font = "10px ui-monospace, Menlo, monospace";
  pctx.fillStyle = "#5ac8fa";
  pctx.fillText("upper", frame.pad.l + 8, frame.pad.t + 12);
  pctx.fillStyle = "#ff9f43";
  pctx.fillText("lower", frame.pad.l + 8, frame.pad.t + 25);
}

function drawSweepPlot(polar) {
  if (!derived.sweep) derived.sweep = sim.sweep(-16, 16, 41);
  const sweep = derived.sweep;
  const frame = polar
    ? plotFrame("Drag polar", "Cd", "Cl")
    : plotFrame("Lift curve", "α (deg)", "Cl");
  if (!sweep || sweep.length < 6) return;

  let xMin = polar ? Infinity : -16;
  let xMax = polar ? -Infinity : 16;
  let yMin = Infinity;
  let yMax = -Infinity;
  for (let i = 0; i < sweep.length; i += 3) {
    const cd = sweep[i + 2];
    const cl = sweep[i + 1];
    if (polar) {
      xMin = Math.min(xMin, cd);
      xMax = Math.max(xMax, cd);
    }
    yMin = Math.min(yMin, cl);
    yMax = Math.max(yMax, cl);
  }
  if (polar) {
    xMin = Math.min(xMin, 0);
    xMax = Math.max(xMax, 0.01);
  }
  yMin = Math.min(yMin, 0) - 0.15;
  yMax = Math.max(yMax, 0) + 0.15;
  const padX = (xMax - xMin) * 0.06;
  xMin -= padX;
  xMax += padX;

  plotGrid(frame, xMin, xMax, yMin, yMax);

  pctx.beginPath();
  for (let i = 0; i < sweep.length; i += 3) {
    const x = polar ? sweep[i + 2] : sweep[i];
    const y = sweep[i + 1];
    const px = sx(x, xMin, xMax, frame);
    const py = sy(y, yMin, yMax, frame);
    if (i === 0) pctx.moveTo(px, py);
    else pctx.lineTo(px, py);
  }
  pctx.strokeStyle = "#a78bfa";
  pctx.lineWidth = 1.9;
  pctx.shadowColor = "#a78bfa";
  pctx.shadowBlur = 9;
  pctx.stroke();
  pctx.shadowBlur = 0;

  // current operating point
  const alpha = parseFloat(alphaSlider.value);
  const cl = sim.out(G.CL);
  const cd = sim.out(G.CD);
  const cx = polar ? cd : alpha;
  const cy = cl;
  if (cx >= xMin && cx <= xMax && cy >= yMin && cy <= yMax) {
    const px = sx(cx, xMin, xMax, frame);
    const py = sy(cy, yMin, yMax, frame);
    pctx.fillStyle = "#f87171";
    pctx.shadowColor = "#f87171";
    pctx.shadowBlur = 10;
    pctx.beginPath();
    pctx.arc(px, py, 4, 0, Math.PI * 2);
    pctx.fill();
    pctx.shadowBlur = 0;
    pctx.fillStyle = "rgba(248, 113, 113, 0.85)";
    pctx.font = "10px ui-monospace, Menlo, monospace";
    pctx.fillText(`α ${alpha.toFixed(1)}°`, px + 8, py - 6);
  }
}

/* ------------------------------------------------------------ csv export */
$("#export-csv").addEventListener("click", () => {
  const s = derived.surface;
  if (!s) return;
  const rows = ["x,y,cp,v_over_vinf,upper"];
  for (let i = 0; i < s.length; i += 5) {
    rows.push(`${s[i].toFixed(6)},${s[i + 1].toFixed(6)},${s[i + 2].toFixed(6)},${s[i + 3].toFixed(6)},${s[i + 4] > 0.5 ? 1 : 0}`);
  }
  const blob = new Blob([rows.join("\n")], { type: "text/csv" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = "foilsim-surface.csv";
  a.click();
  URL.revokeObjectURL(url);
});

/* -------------------------------------------------------------- keyboard */
window.addEventListener("keydown", (ev) => {
  const tag = document.activeElement?.tagName;
  if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
  if (ev.key === "ArrowLeft" || ev.key === "ArrowRight") {
    const step = ev.key === "ArrowLeft" ? -0.5 : 0.5;
    const v = clamp(parseFloat(alphaSlider.value) + step, -15, 15);
    alphaSlider.value = String(v);
    alphaSlider.dispatchEvent(new Event("input"));
    ev.preventDefault();
  }
});

/* ------------------------------------------------------------------ loop */
let lastT = performance.now();

function frame(now) {
  const dt = Math.min(0.05, (now - lastT) / 1000);
  lastT = now;

  const target = -rad(parseFloat(alphaSlider.value));
  view.alpha += (target - view.alpha) * Math.min(1, dt * 10);

  if (state.view === "particles") {
    const speedScale = 0.8 + 0.4 * Math.min(2, parseFloat(speedSlider.value) / 30);
    sim.stepParticles(dt * speedScale);
    particleData = sim.particles();
  }

  drawStage(now / 1000);
  requestAnimationFrame(frame);
}

/* ------------------------------------------------------------------ boot */
function boot() {
  resizeStage();
  resizePlot();
  updateShapeControls();
  syncControlsFromSim();
  solveNow();
  requestAnimationFrame(frame);
  new ResizeObserver(() => {
    resizeStage();
    resizePlot();
    drawPlot();
  }).observe(document.body);
  window.addEventListener("resize", () => {
    resizeStage();
    resizePlot();
    drawPlot();
  });
}

boot();

// Debug handle for the browser console / automated checks.
window.__foilsim = { sim, state, derived, solveNow, drawPlot };
