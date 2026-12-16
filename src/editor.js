// Editor: Screenshot nachträglich bearbeiten – Zeichnen, Zuschneiden, Schwärzen,
// Rahmen & Hintergrund – und exportieren. Formen liegen in Bild-Pixeln vor.

import { invoke, applyTheme, toImageData, toast, tooltips } from './shared/tauri.js';
import { icon } from './shared/icons.js';
import * as A from './shared/annotate.js';

const ACTION = { copy: 0, save: 1, saveAs: 2, pin: 3, ocr: 4 };
const TOOLS = [
  ['crop', 'Zuschneiden', 'K'],
  ['rect', 'Rechteck', 'R'],
  ['ellipse', 'Ellipse', 'E'],
  ['arrow', 'Pfeil', 'A'],
  ['line', 'Linie', 'L'],
  ['pen', 'Stift', 'P'],
  ['marker', 'Textmarker', 'M'],
  ['text', 'Text', 'T'],
  ['pixelate', 'Verpixeln', 'B'],
  ['counter', 'Nummer', 'N'],
];
const BACKGROUNDS = {
  none: null,
  ocean: ['#4c82ff', '#8b5cf6'],
  sunset: ['#ff7a59', '#ff3d77'],
  mint: ['#00c6a7', '#1e90ff'],
  peach: ['#f6d365', '#fda085'],
  forest: ['#134e5e', '#71b280'],
  night: ['#232526', '#414345'],
  cloud: ['#e0eafc', '#cfdef3'],
  white: ['#ffffff', '#ffffff'],
  black: ['#111214', '#111214'],
};
const HANDLE_CURSOR = { n: 'ns-resize', s: 'ns-resize', e: 'ew-resize', w: 'ew-resize', ne: 'nesw-resize', sw: 'nesw-resize', nw: 'nwse-resize', se: 'nwse-resize' };

const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
const bar = $('#bar');
const stage = $('#stage');
const view = $('#view');
const popover = $('#popover');
const panel = $('#panel');
const cropbar = $('#cropbar');
const zoomLabel = $('#zoom .zlabel');

const src = document.createElement('canvas'); // Originalbild
const style = loadJson('snapr.style', { color: A.COLORS[0], size: 'm' });
if (!A.COLORS.includes(style.color)) style.color = A.COLORS[0];
if (!(style.size in A.SIZES)) style.size = 'm';

const E = {
  W: 0,
  H: 0,
  ui: Math.max(1, window.devicePixelRatio || 1),
  crop: null,
  draft: null,
  shapes: [],
  redo: [],
  current: null,
  tool: 'arrow',
  lastTool: 'arrow',
  drag: null,
  editing: null,
  zoom: 'fit',
  busy: false,
  frame: loadJson('snapr.frame', { on: false, bg: 'ocean', pad: 64, radius: 12, shadow: true }),
};

// ---------------------------------------------------------------- Start

async function init() {
  buildBar();
  buildPanel();
  try {
    const cfg = await invoke('get_settings');
    applyTheme(cfg.settings.theme, cfg.settings.accent);
  } catch {
    /* Standard */
  }
  const img = toImageData(await invoke('editor_image'));
  src.width = E.W = img.width;
  src.height = E.H = img.height;
  src.getContext('2d').putImageData(img, 0, 0);
  E.crop = { x: 0, y: 0, w: E.W, h: E.H };
  render();
  await invoke('window_ready');
}

// ---------------------------------------------------------------- Geometrie

const cropping = () => E.tool === 'crop';
const framed = () => E.frame.on && !cropping();

function layout() {
  const c = cropping() ? { x: 0, y: 0, w: E.W, h: E.H } : E.crop;
  const pad = framed() ? Math.round(E.frame.pad * E.ui) : 0;
  return { c, pad, w: c.w + pad * 2, h: c.h + pad * 2 };
}

function canvasPoint(e) {
  const r = view.getBoundingClientRect();
  return { x: ((e.clientX - r.left) * view.width) / r.width, y: ((e.clientY - r.top) * view.height) / r.height };
}

function toImage(p) {
  const L = layout();
  return { x: Math.round(p.x - L.pad + L.c.x), y: Math.round(p.y - L.pad + L.c.y) };
}

function toClient(x, y) {
  const L = layout();
  const r = view.getBoundingClientRect();
  const k = r.width / view.width;
  return { x: r.left + (x - L.c.x + L.pad) * k, y: r.top + (y - L.c.y + L.pad) * k, k };
}

const clamp = (v, a, b) => Math.min(Math.max(v, a), b);
const isFull = (r) => r.x <= 0 && r.y <= 0 && r.w >= E.W && r.h >= E.H;
const inRect = (r, p) => p.x >= r.x && p.y >= r.y && p.x <= r.x + r.w && p.y <= r.y + r.h;
const clampTo = (r, p) => ({ x: clamp(p.x, r.x, r.x + r.w), y: clamp(p.y, r.y, r.y + r.h) });
const rectFrom = (a, b) => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  w: Math.max(1, Math.abs(b.x - a.x)),
  h: Math.max(1, Math.abs(b.y - a.y)),
});

// ---------------------------------------------------------------- Zeichnen

/** Bild mit Formen (und ggf. Rahmen) auf eine Leinwand bringen. */
function compose(canvas, L) {
  if (canvas.width !== L.w || canvas.height !== L.h) {
    canvas.width = L.w;
    canvas.height = L.h;
  }
  const t = canvas.getContext('2d');
  const { c, pad } = L;
  t.clearRect(0, 0, L.w, L.h);
  const withFrame = framed();
  const radius = withFrame ? E.frame.radius * E.ui : 0;

  if (withFrame) {
    const bg = BACKGROUNDS[E.frame.bg];
    if (bg) {
      const g = t.createLinearGradient(0, 0, L.w, L.h);
      g.addColorStop(0, bg[0]);
      g.addColorStop(1, bg[1]);
      t.fillStyle = g;
      t.fillRect(0, 0, L.w, L.h);
    }
    if (E.frame.shadow && pad > 0) {
      t.save();
      t.shadowColor = 'rgba(0, 0, 0, 0.35)';
      t.shadowBlur = 36 * E.ui;
      t.shadowOffsetY = 12 * E.ui;
      t.fillStyle = '#000';
      t.beginPath();
      t.roundRect(pad, pad, c.w, c.h, radius);
      t.fill();
      t.restore();
    }
  }
  t.save();
  t.beginPath();
  t.roundRect(pad, pad, c.w, c.h, radius);
  t.clip();
  t.translate(pad - c.x, pad - c.y);
  t.drawImage(src, 0, 0);
  A.drawShapes(t, E.shapes, src);
  if (E.current) A.drawShape(t, E.current, src);
  t.restore();
}

let frameReq = 0;
function render() {
  if (!frameReq) frameReq = requestAnimationFrame(paint);
}

function paint() {
  frameReq = 0;
  if (!E.W) return;
  const L = layout();
  compose(view, L);
  if (cropping()) drawCropUi(view.getContext('2d'));
  applyZoom();
  syncBar();
}

function drawCropUi(t) {
  const d = E.draft;
  const lw = Math.max(1, E.ui);
  t.fillStyle = 'rgba(6, 8, 12, 0.55)';
  t.fillRect(0, 0, E.W, d.y);
  t.fillRect(0, d.y, d.x, d.h);
  t.fillRect(d.x + d.w, d.y, E.W - d.x - d.w, d.h);
  t.fillRect(0, d.y + d.h, E.W, E.H - d.y - d.h);
  t.strokeStyle = '#fff';
  t.lineWidth = lw;
  t.strokeRect(d.x + lw / 2, d.y + lw / 2, d.w - lw, d.h - lw);
  // Drittel-Raster
  t.strokeStyle = 'rgba(255,255,255,0.35)';
  t.beginPath();
  for (const k of [1, 2]) {
    t.moveTo(d.x + (d.w * k) / 3, d.y);
    t.lineTo(d.x + (d.w * k) / 3, d.y + d.h);
    t.moveTo(d.x, d.y + (d.h * k) / 3);
    t.lineTo(d.x + d.w, d.y + (d.h * k) / 3);
  }
  t.stroke();
  const len = 18 * E.ui;
  t.strokeStyle = '#fff';
  t.lineWidth = 4 * E.ui;
  for (const [x, y, sx, sy] of [
    [d.x, d.y, 1, 1],
    [d.x + d.w, d.y, -1, 1],
    [d.x, d.y + d.h, 1, -1],
    [d.x + d.w, d.y + d.h, -1, -1],
  ]) {
    t.beginPath();
    t.moveTo(x + sx * len, y);
    t.lineTo(x, y);
    t.lineTo(x, y + sy * len);
    t.stroke();
  }
}

// ---------------------------------------------------------------- Zoom

function fitFactor() {
  const L = layout();
  const aw = stage.clientWidth - 80;
  const ah = stage.clientHeight - 80;
  const cssW = L.w / E.ui;
  const cssH = L.h / E.ui;
  return Math.min(1, aw / cssW, ah / cssH);
}

function applyZoom() {
  const z = E.zoom === 'fit' ? fitFactor() : E.zoom;
  view.style.width = `${(view.width / E.ui) * z}px`;
  view.style.height = `${(view.height / E.ui) * z}px`;
  zoomLabel.textContent = `${Math.round(z * 100)} %`;
}

function zoomBy(f) {
  const z = E.zoom === 'fit' ? fitFactor() : E.zoom;
  E.zoom = clamp(z * f, 0.1, 8);
  applyZoom();
}

$('#zoom').addEventListener('click', (e) => {
  const b = e.target.closest('[data-zoom]');
  if (!b) return;
  if (b.dataset.zoom === 'in') zoomBy(1.25);
  if (b.dataset.zoom === 'out') zoomBy(0.8);
  if (b.dataset.zoom === 'fit') {
    E.zoom = E.zoom === 'fit' ? 1 : 'fit';
    applyZoom();
  }
});
stage.addEventListener(
  'wheel',
  (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    zoomBy(e.deltaY < 0 ? 1.1 : 1 / 1.1);
  },
  { passive: false }
);
window.addEventListener('resize', () => E.zoom === 'fit' && applyZoom());

// ---------------------------------------------------------------- Werkzeugleiste

function buildBar() {
  const tools = TOOLS.map(([id, label, key]) => `<button class="ibtn" data-tool="${id}" data-tip="${label}" data-key="${key}">${icon(id)}</button>`).join('');
  bar.innerHTML = `
    ${tools}
    <span class="sep"></span>
    <button class="ibtn" data-act="style" data-tip="Farbe & Stärke" data-key="1–8"><span class="dot"></span></button>
    <span class="sep"></span>
    <button class="ibtn" data-act="undo" data-tip="Rückgängig" data-key="Strg Z">${icon('undo')}</button>
    <button class="ibtn" data-act="redo" data-tip="Wiederholen" data-key="Strg Y">${icon('redo')}</button>
    <button class="ibtn" data-act="redact" data-tip="Sensible Daten schwärzen" data-key="X">${icon('shield')}</button>
    <div class="spacer"></div>
    <button class="ibtn" data-act="frame" data-tip="Rahmen & Hintergrund" data-key="F">${icon('frame')}</button>
    <button class="ibtn" data-act="ocr" data-tip="Text erkennen & kopieren" data-key="O">${icon('ocr')}</button>
    <button class="ibtn" data-act="pin" data-tip="Anpinnen">${icon('pin')}</button>
    <span class="sep"></span>
    <button class="ibtn" data-act="saveAs" data-tip="Speichern unter …" data-key="Strg Shift S">${icon('saveas')}</button>
    <button class="ibtn" data-act="save" data-tip="Speichern" data-key="Strg S">${icon('save')}</button>
    <button class="ibtn primary text" data-act="copy" data-tip="Kopieren" data-key="Strg C">${icon('copy')}<span>Kopieren</span></button>`;

  popover.innerHTML =
    A.COLORS.map((c, i) => `<button class="c" data-color="${c}" style="background:${c}" title="Farbe ${i + 1}"></button>`).join('') +
    `<div class="sizes">${Object.keys(A.SIZES)
      .map((k) => {
        const d = { s: 5, m: 8, l: 12 }[k];
        return `<button data-size="${k}" title="${{ s: 'Dünn', m: 'Mittel', l: 'Dick' }[k]}"><i style="width:${d}px;height:${d}px"></i></button>`;
      })
      .join('')}</div>`;

  $('[data-zoom="in"]').innerHTML = icon('zoomin');
  $('[data-zoom="out"]').innerHTML = icon('zoomout');
}

function syncBar() {
  bar.querySelectorAll('[data-tool]').forEach((b) => b.classList.toggle('on', b.dataset.tool === E.tool));
  bar.querySelector('.dot').style.background = style.color;
  bar.querySelector('[data-act="undo"]').disabled = E.shapes.length === 0;
  bar.querySelector('[data-act="redo"]').disabled = E.redo.length === 0;
  bar.querySelector('[data-act="frame"]').classList.toggle('on', !panel.hidden);
  popover.querySelectorAll('[data-color]').forEach((b) => b.classList.toggle('on', b.dataset.color === style.color));
  popover.querySelectorAll('[data-size]').forEach((b) => b.classList.toggle('on', b.dataset.size === style.size));
  cropbar.hidden = !cropping();
}

bar.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.tool) return setTool(b.dataset.tool);
  switch (b.dataset.act) {
    case 'style': {
      popover.hidden = !popover.hidden;
      const r = b.getBoundingClientRect();
      popover.style.left = `${Math.max(8, r.left + r.width / 2 - popover.offsetWidth / 2)}px`;
      popover.style.top = `${r.bottom + 8}px`;
      return;
    }
    case 'undo':
      return undo();
    case 'redo':
      return redo();
    case 'redact':
      return redact();
    case 'frame':
      return togglePanel();
    default:
      if (b.dataset.act in ACTION) return exportAs(ACTION[b.dataset.act]);
  }
});

popover.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.color) setColor(b.dataset.color);
  if (b.dataset.size) {
    style.size = b.dataset.size;
    saveJson('snapr.style', style);
    syncBar();
  }
});
document.addEventListener('pointerdown', (e) => {
  if (!popover.hidden && !e.target.closest('#popover, [data-act="style"]')) popover.hidden = true;
});

function setTool(tool) {
  commitText();
  if (tool === 'crop' && !cropping()) {
    E.draft = { ...E.crop };
  } else if (tool !== 'crop' && cropping()) {
    E.crop = { ...E.draft }; // Werkzeugwechsel übernimmt den Zuschnitt
  }
  if (tool !== 'crop') E.lastTool = tool;
  E.tool = tool;
  popover.hidden = true;
  view.style.cursor = tool === 'text' ? 'text' : 'crosshair';
  render();
}

function setColor(color) {
  style.color = color;
  saveJson('snapr.style', style);
  if (E.editing) E.editing.el.style.color = color;
  syncBar();
}

const shapeStyle = () => ({ color: style.color, width: A.SIZES[style.size] * E.ui, font: A.FONTS[style.size] * E.ui });

function push(shape) {
  E.shapes.push(shape);
  E.redo = [];
  render();
}

function undo() {
  if (E.editing) return commitText(false);
  const s = E.shapes.pop();
  if (s) E.redo.push(s);
  render();
}

function redo() {
  const s = E.redo.pop();
  if (s) E.shapes.push(s);
  render();
}

// ---------------------------------------------------------------- Zuschneiden

function cropHandles(r) {
  const cx = r.x + r.w / 2;
  const cy = r.y + r.h / 2;
  return { nw: [r.x, r.y], n: [cx, r.y], ne: [r.x + r.w, r.y], w: [r.x, cy], e: [r.x + r.w, cy], sw: [r.x, r.y + r.h], s: [cx, r.y + r.h], se: [r.x + r.w, r.y + r.h] };
}

function hitHandle(p) {
  const tol = (12 * view.width) / view.getBoundingClientRect().width;
  for (const [name, [x, y]] of Object.entries(cropHandles(E.draft))) {
    if (Math.abs(p.x - x) <= tol && Math.abs(p.y - y) <= tol) return name;
  }
  return null;
}

function resizeRect(o, h, dx, dy) {
  let x0 = o.x;
  let y0 = o.y;
  let x1 = o.x + o.w;
  let y1 = o.y + o.h;
  if (h.includes('w')) x0 += dx;
  if (h.includes('e')) x1 += dx;
  if (h.includes('n')) y0 += dy;
  if (h.includes('s')) y1 += dy;
  return rectFrom({ x: clamp(x0, 0, E.W), y: clamp(y0, 0, E.H) }, { x: clamp(x1, 0, E.W), y: clamp(y1, 0, E.H) });
}

cropbar.addEventListener('click', (e) => {
  const act = e.target.closest('[data-crop]')?.dataset.crop;
  if (act === 'reset') {
    E.draft = { x: 0, y: 0, w: E.W, h: E.H };
    render();
  } else if (act === 'cancel') {
    E.draft = { ...E.crop };
    setTool(E.lastTool);
  } else if (act === 'apply') {
    setTool(E.lastTool);
  }
});

// ---------------------------------------------------------------- Maus

view.addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || E.busy) return;
  if (E.editing) return commitText();
  const p = toImage(canvasPoint(e));
  view.setPointerCapture(e.pointerId);

  if (cropping()) {
    const h = hitHandle(p);
    if (h) E.drag = { kind: 'resize', handle: h, orig: { ...E.draft }, start: p };
    else if (inRect(E.draft, p) && !isFull(E.draft)) E.drag = { kind: 'move', orig: { ...E.draft }, start: p };
    else E.drag = { kind: 'new', start: p };
    return;
  }
  const q = clampTo(E.crop, p);
  if (E.tool === 'text') return openText(q);
  if (E.tool === 'counter') {
    const n = 1 + E.shapes.filter((s) => s.type === 'counter').length;
    return push(A.makeCounter(q, n, shapeStyle()));
  }
  E.current = A.create(E.tool, q, shapeStyle());
  E.drag = { kind: 'draw' };
  render();
});

view.addEventListener('pointermove', (e) => {
  const p = toImage(canvasPoint(e));
  const d = E.drag;
  if (!d) {
    if (cropping()) {
      const h = hitHandle(p);
      view.style.cursor = h ? HANDLE_CURSOR[h] : inRect(E.draft, p) && !isFull(E.draft) ? 'move' : 'crosshair';
    }
    return;
  }
  if (d.kind === 'draw') A.update(E.current, clampTo(E.crop, p), e.shiftKey);
  else if (d.kind === 'new') E.draft = rectFrom(clampTo({ x: 0, y: 0, w: E.W, h: E.H }, d.start), clampTo({ x: 0, y: 0, w: E.W, h: E.H }, p));
  else if (d.kind === 'move') {
    const o = d.orig;
    E.draft = { ...o, x: clamp(o.x + p.x - d.start.x, 0, E.W - o.w), y: clamp(o.y + p.y - d.start.y, 0, E.H - o.h) };
  } else if (d.kind === 'resize') E.draft = resizeRect(d.orig, d.handle, p.x - d.start.x, p.y - d.start.y);
  render();
});

view.addEventListener('pointerup', () => {
  const d = E.drag;
  E.drag = null;
  if (d?.kind === 'draw') {
    if (E.current && !A.isEmpty(E.current)) push(E.current);
    E.current = null;
  }
  if (d?.kind === 'new' && (E.draft.w < 4 || E.draft.h < 4)) E.draft = { ...E.crop };
  render();
});

// ---------------------------------------------------------------- Text

function openText(p) {
  const st = shapeStyle();
  const pos = toClient(p.x, p.y);
  const el = document.createElement('textarea');
  el.className = 'text-edit';
  el.spellcheck = false;
  el.rows = 1;
  el.style.left = `${pos.x}px`;
  el.style.top = `${pos.y}px`;
  el.style.color = st.color;
  el.style.fontSize = `${st.font * pos.k}px`;
  const grow = () => {
    el.style.width = '0px';
    el.style.height = '0px';
    el.style.width = `${Math.max(40, el.scrollWidth + 4)}px`;
    el.style.height = `${el.scrollHeight}px`;
  };
  el.addEventListener('input', grow);
  el.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Escape') commitText(false);
    else if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      commitText();
    }
  });
  document.body.appendChild(el);
  E.editing = { el, x: p.x, y: p.y, style: st };
  grow();
  requestAnimationFrame(() => el.focus());
}

function commitText(keep = true) {
  const ed = E.editing;
  if (!ed) return;
  E.editing = null;
  const text = ed.el.value.replace(/\s+$/, '');
  ed.el.remove();
  if (keep && text) push(A.makeText({ x: ed.x, y: ed.y }, text, { ...ed.style, color: style.color }));
  else render();
}

// ---------------------------------------------------------------- Schwärzen

async function redact() {
  if (E.busy) return;
  E.busy = true;
  toast('Suche sensible Daten …', 4000);
  try {
    const words = await invoke('editor_ocr');
    const rects = A.findSensitive(words, 3 * E.ui);
    rects.forEach((r) => E.shapes.push(A.redactShape(r)));
    E.redo = [];
    render();
    toast(rects.length ? `${rects.length} Stelle${rects.length > 1 ? 'n' : ''} verpixelt` : 'Nichts Sensibles gefunden');
  } catch (err) {
    toast(String(err), 3000);
  } finally {
    E.busy = false;
  }
}

// ---------------------------------------------------------------- Rahmen-Panel

function buildPanel() {
  $('#backgrounds').innerHTML = Object.entries(BACKGROUNDS)
    .map(([k, v]) => `<button data-bg="${k}" title="${k === 'none' ? 'Transparent' : k}" ${v ? `style="background:linear-gradient(135deg, ${v[0]}, ${v[1]})"` : ''}></button>`)
    .join('');
  syncPanel();
}

function syncPanel() {
  $$('[data-frame]').forEach((el) => {
    const key = el.dataset.frame;
    if (el.type === 'checkbox') el.checked = !!E.frame[key];
    else el.value = E.frame[key];
  });
  $('[data-out="pad"]').textContent = `${E.frame.pad} px`;
  $('[data-out="radius"]').textContent = `${E.frame.radius} px`;
  $$('#backgrounds button').forEach((b) => b.classList.toggle('on', b.dataset.bg === E.frame.bg));
}

function setFrame(key, value) {
  E.frame[key] = value;
  if (key !== 'on') E.frame.on = true;
  saveJson('snapr.frame', E.frame);
  syncPanel();
  render();
}

function togglePanel() {
  panel.hidden = !panel.hidden;
  if (!panel.hidden && !E.frame.on) setFrame('on', true);
  syncBar();
  setTimeout(() => E.zoom === 'fit' && applyZoom(), 0);
}

$$('[data-frame]').forEach((el) =>
  el.addEventListener('input', () => setFrame(el.dataset.frame, el.type === 'checkbox' ? el.checked : Number(el.value)))
);
$('#backgrounds').addEventListener('click', (e) => {
  const b = e.target.closest('[data-bg]');
  if (b) setFrame('bg', b.dataset.bg);
});

// ---------------------------------------------------------------- Export

async function exportAs(action) {
  if (E.busy) return;
  commitText();
  if (cropping()) setTool(E.lastTool);
  E.busy = true;
  try {
    const out = document.createElement('canvas');
    compose(out, layout());
    const pixels = out.getContext('2d').getImageData(0, 0, out.width, out.height).data;
    const bytes = new Uint8Array(12 + pixels.length);
    const dv = new DataView(bytes.buffer);
    dv.setUint32(0, action, true);
    dv.setUint32(4, out.width, true);
    dv.setUint32(8, out.height, true);
    bytes.set(pixels, 12);
    const res = await invoke('editor_export', bytes);
    const name = (p) => p.split(/[\\/]/).pop();
    const msg = {
      [ACTION.copy]: 'Kopiert',
      [ACTION.save]: `Gespeichert: ${name(res || '')}`,
      [ACTION.saveAs]: res ? `Gespeichert: ${name(res)}` : null,
      [ACTION.pin]: 'Angepinnt',
      [ACTION.ocr]: `Text kopiert · ${(res || '').length} Zeichen`,
    }[action];
    if (msg) toast(msg);
  } catch (err) {
    toast(String(err), 3000);
  } finally {
    E.busy = false;
  }
}

// ---------------------------------------------------------------- Tastatur

window.addEventListener('keydown', (e) => {
  if (E.editing) return;
  const ctrl = e.ctrlKey || e.metaKey;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (ctrl) {
    if (k === 'z') return e.preventDefault(), e.shiftKey ? redo() : undo();
    if (k === 'y') return e.preventDefault(), redo();
    if (k === 'c') return e.preventDefault(), exportAs(ACTION.copy);
    if (k === 's') return e.preventDefault(), exportAs(e.shiftKey ? ACTION.saveAs : ACTION.save);
    if (k === '0') return e.preventDefault(), ((E.zoom = 'fit'), applyZoom());
    if (k === '+' || k === '=') return e.preventDefault(), zoomBy(1.25);
    if (k === '-') return e.preventDefault(), zoomBy(0.8);
    return;
  }
  if (cropping()) {
    if (k === 'Enter') return setTool(E.lastTool);
    if (k === 'Escape') {
      E.draft = { ...E.crop };
      return setTool(E.lastTool);
    }
  }
  if (k === 'Escape') return (popover.hidden = true);
  if (e.altKey) return;
  if (/^[1-8]$/.test(k)) return setColor(A.COLORS[Number(k) - 1]);
  if (k === 'f') return togglePanel();
  if (k === 'o') return exportAs(ACTION.ocr);
  if (k === 'x') return redact();
  const tool = TOOLS.find((t) => t[2].toLowerCase() === k);
  if (tool) setTool(tool[0]);
});

// ---------------------------------------------------------------- Hilfen

function loadJson(key, fallback) {
  try {
    return { ...fallback, ...JSON.parse(localStorage.getItem(key) || '{}') };
  } catch {
    return { ...fallback };
  }
}

function saveJson(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* egal */
  }
}

tooltips(document);
init().catch((err) => toast(String(err), 4000));
