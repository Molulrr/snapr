// Capture-Overlay: Auswahl, Lupe, Fenster-Erkennung und Annotation auf dem
// eingefrorenen Bildschirm. Alle Koordinaten im Zustand sind Bild-Pixel (physisch).

import { invoke, listen, windowLabel, applyTheme, toImageData, toast } from './shared/tauri.js';
import { icon } from './shared/icons.js';
import * as A from './shared/annotate.js';

const MONITOR = Number(windowLabel().split('-')[1] || 0);
const ACTION = { copy: 0, save: 1, pin: 2, scroll: 3, ocr: 4, edit: 5 };
const TOOLS = [
  ['select', 'Auswahl anpassen', 'V'],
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
const CURSORS = { n: 'ns-resize', s: 'ns-resize', e: 'ew-resize', w: 'ew-resize', ne: 'nesw-resize', sw: 'nesw-resize', nw: 'nwse-resize', se: 'nwse-resize' };
const DIM = 'rgba(6, 8, 12, 0.52)';

const $ = (s) => document.querySelector(s);
const bg = $('#bg');
const fx = $('#fx');
const bctx = bg.getContext('2d', { willReadFrequently: true });
const ctx = fx.getContext('2d');
const toolbar = $('#toolbar');
const badge = $('#badge');
const popover = $('#popover');
const loupe = $('#loupe');
const lcan = loupe.querySelector('canvas');
const lctx = lcan.getContext('2d');
const hint = $('#hint');
const wfPill = $('#workflow');
const tiny = document.createElement('canvas');
tiny.width = tiny.height = 11;
const tctx = tiny.getContext('2d', { willReadFrequently: true });

const prefs = loadPrefs();
let S = blank();
let accent = '#4c82ff';

function blank() {
  return {
    session: 0,
    ready: false,
    busy: false,
    W: 0,
    H: 0,
    scale: 1,
    detect: true,
    magnifier: true,
    windows: [],
    sel: null,
    hover: null,
    drag: null,
    tool: 'select',
    shapes: [],
    redo: [],
    current: null,
    editing: null,
    mouse: null,
    workflow: null,
  };
}

// ---------------------------------------------------------------- Lebenszyklus

async function open(p) {
  if (!p || p.index !== MONITOR || p.session === S.session) return;
  reset();
  S.session = p.session;
  S.scale = p.scale || 1;
  S.detect = p.detectWindows;
  S.magnifier = p.showMagnifier;
  S.workflow = p.workflow || null;
  applyTheme(p.theme);
  wfPill.hidden = !S.workflow;
  wfPill.textContent = S.workflow ? `Workflow: ${S.workflow}` : '';
  toolbar.querySelector('[data-act="copy"] span').textContent = S.workflow ? 'Fertig' : 'Kopieren';
  accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || accent;

  const img = toImageData(await invoke('get_frame', { index: MONITOR }));
  if (p.session !== S.session) return;
  S.W = bg.width = fx.width = img.width;
  S.H = bg.height = fx.height = img.height;
  bctx.putImageData(img, 0, 0);
  S.windows = S.detect ? await invoke('get_windows', { index: MONITOR }) : [];
  S.ready = true;
  paint();
  await invoke('overlay_ready', { session: p.session });
  flashHint();
}

function reset() {
  if (S.editing) S.editing.el.remove();
  S = blank();
  bg.width = bg.height = fx.width = fx.height = 1;
  toolbar.hidden = badge.hidden = popover.hidden = loupe.hidden = wfPill.hidden = true;
  hint.classList.remove('show');
  document.body.classList.remove('closing');
  fx.style.cursor = 'crosshair';
}

const cancel = () => invoke('overlay_cancel');

async function finish(action) {
  if (!S.ready || S.busy) return;
  if (S.editing) closeText(true);
  const sel = S.sel || S.hover || { x: 0, y: 0, w: S.W, h: S.H };
  S.busy = true;

  const { x, y, w, h } = sel;
  if (action === ACTION.scroll) {
    const head = new Uint8Array(24);
    const hv = new DataView(head.buffer);
    [action, MONITOR].forEach((v, i) => hv.setUint32(i * 4, v, true));
    hv.setInt32(8, x, true);
    hv.setInt32(12, y, true);
    hv.setUint32(16, w, true);
    hv.setUint32(20, h, true);
    document.body.classList.add('closing');
    return invoke('overlay_finish', head).catch((err) => {
      S.busy = false;
      document.body.classList.remove('closing');
      toast(`Fehler: ${err}`);
    });
  }
  const out = document.createElement('canvas');
  out.width = w;
  out.height = h;
  const octx = out.getContext('2d');
  octx.drawImage(bg, x, y, w, h, 0, 0, w, h);
  octx.translate(-x, -y);
  A.drawShapes(octx, S.shapes, bg);
  const pixels = octx.getImageData(0, 0, w, h).data;

  const bytes = new Uint8Array(24 + pixels.length);
  const dv = new DataView(bytes.buffer);
  dv.setUint32(0, action, true);
  dv.setUint32(4, MONITOR, true);
  dv.setInt32(8, x, true);
  dv.setInt32(12, y, true);
  dv.setUint32(16, w, true);
  dv.setUint32(20, h, true);
  bytes.set(pixels, 24);

  document.body.classList.add('closing');
  try {
    await invoke('overlay_finish', bytes);
  } catch (err) {
    S.busy = false;
    document.body.classList.remove('closing');
    toast(`Fehler: ${err}`);
  }
}

// ---------------------------------------------------------------- Zeichnen

let frameReq = 0;
const render = () => {
  if (!frameReq) frameReq = requestAnimationFrame(paint);
};

function paint() {
  frameReq = 0;
  if (!S.ready) return;
  const { W, H, sel } = S;
  const lw = Math.max(1, Math.round(S.scale));
  ctx.clearRect(0, 0, W, H);
  ctx.fillStyle = DIM;

  if (!sel) {
    ctx.fillRect(0, 0, W, H);
    if (S.hover) {
      const r = S.hover;
      ctx.clearRect(r.x, r.y, r.w, r.h);
      ctx.save();
      ctx.globalAlpha = 0.12;
      ctx.fillStyle = accent;
      ctx.fillRect(r.x, r.y, r.w, r.h);
      ctx.restore();
      ctx.strokeStyle = accent;
      ctx.lineWidth = lw * 2;
      ctx.strokeRect(r.x + lw, r.y + lw, r.w - lw * 2, r.h - lw * 2);
    }
  } else {
    ctx.fillRect(0, 0, W, sel.y);
    ctx.fillRect(0, sel.y, sel.x, sel.h);
    ctx.fillRect(sel.x + sel.w, sel.y, W - sel.x - sel.w, sel.h);
    ctx.fillRect(0, sel.y + sel.h, W, H - sel.y - sel.h);

    ctx.save();
    ctx.beginPath();
    ctx.rect(sel.x, sel.y, sel.w, sel.h);
    ctx.clip();
    A.drawShapes(ctx, S.shapes, bg);
    if (S.current) A.drawShape(ctx, S.current, bg);
    ctx.restore();

    ctx.strokeStyle = accent;
    ctx.lineWidth = lw;
    ctx.strokeRect(sel.x - lw / 2, sel.y - lw / 2, sel.w + lw, sel.h + lw);
    if (showHandles()) drawHandles(sel, lw);
  }
  placeUi();
}

const showHandles = () => S.sel && S.tool === 'select' && (!S.drag || S.drag.kind !== 'new');

function handlePoints(r) {
  const cx = r.x + r.w / 2;
  const cy = r.y + r.h / 2;
  return {
    nw: [r.x, r.y], n: [cx, r.y], ne: [r.x + r.w, r.y],
    w: [r.x, cy], e: [r.x + r.w, cy],
    sw: [r.x, r.y + r.h], s: [cx, r.y + r.h], se: [r.x + r.w, r.y + r.h],
  };
}

function drawHandles(r, lw) {
  const rad = 4.5 * S.scale;
  ctx.fillStyle = '#fff';
  ctx.strokeStyle = accent;
  ctx.lineWidth = 1.5 * lw;
  for (const [x, y] of Object.values(handlePoints(r))) {
    ctx.beginPath();
    ctx.arc(x, y, rad, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  }
}

// ---------------------------------------------------------------- UI um die Auswahl

const css = (v) => (v * fx.clientWidth) / S.W;

function placeUi() {
  const sel = S.sel;
  const dragging = S.drag && S.drag.kind !== 'draw';
  if (!sel) {
    toolbar.hidden = badge.hidden = popover.hidden = true;
    return;
  }
  badge.hidden = false;
  badge.textContent = `${sel.w} × ${sel.h}`;
  const bx = css(sel.x);
  let by = css(sel.y) - 28;
  if (by < 6) by = css(sel.y) + 6;
  badge.style.left = `${Math.max(6, bx)}px`;
  badge.style.top = `${by}px`;

  toolbar.hidden = !!dragging;
  if (dragging) {
    popover.hidden = true;
    return;
  }
  const tw = toolbar.offsetWidth;
  const th = toolbar.offsetHeight;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let left = css(sel.x + sel.w) - tw;
  let top = css(sel.y + sel.h) + 10;
  if (top + th > vh - 8) top = css(sel.y) - th - 10;
  if (top < 8) top = css(sel.y + sel.h) - th - 10;
  left = Math.min(Math.max(8, left), vw - tw - 8);
  toolbar.style.left = `${left}px`;
  toolbar.style.top = `${top}px`;

  if (!popover.hidden) {
    const pw = popover.offsetWidth;
    const ph = popover.offsetHeight;
    const anchor = toolbar.querySelector('[data-act="style"]').getBoundingClientRect();
    let pl = Math.min(Math.max(8, anchor.left + anchor.width / 2 - pw / 2), vw - pw - 8);
    let pt = top + th + 6;
    if (pt + ph > vh - 8) pt = top - ph - 6;
    popover.style.left = `${pl}px`;
    popover.style.top = `${pt}px`;
  }
}

function buildToolbar() {
  const tools = TOOLS.map(
    ([id, label, key]) => `<button class="ibtn" data-tool="${id}" title="${label} (${key})">${icon(id)}</button>`
  ).join('');
  toolbar.innerHTML = `
    ${tools}
    <span class="sep"></span>
    <button class="ibtn" data-act="style" title="Farbe & Stärke (1–8)"><span class="dot"></span></button>
    <span class="sep"></span>
    <button class="ibtn" data-act="undo" title="Rückgängig (Strg+Z)">${icon('undo')}</button>
    <button class="ibtn" data-act="redo" title="Wiederholen (Strg+Y)">${icon('redo')}</button>
    <button class="ibtn" data-act="redact" title="Sensible Daten schwärzen (X)">${icon('shield')}</button>
    <span class="sep"></span>
    <button class="ibtn" data-act="close" title="Abbrechen (Esc)">${icon('close')}</button>
    <button class="ibtn" data-act="scroll" title="Scroll-Aufnahme: scrollt automatisch, Maus bewegen stoppt">${icon('scroll')}</button>
    <button class="ibtn" data-act="ocr" title="Text erkennen & kopieren (O)">${icon('ocr')}</button>
    <button class="ibtn" data-act="edit" title="Im Editor öffnen (Strg+E)">${icon('edit')}</button>
    <button class="ibtn" data-act="pin" title="Anpinnen (Strg+T)">${icon('pin')}</button>
    <button class="ibtn" data-act="save" title="Speichern (Strg+S)">${icon('save')}</button>
    <button class="ibtn primary" data-act="copy" title="Kopieren (Enter)">${icon('check')}<span>Kopieren</span></button>`;

  popover.innerHTML =
    A.COLORS.map((c, i) => `<button class="c" data-color="${c}" style="background:${c}" title="Farbe ${i + 1}"></button>`).join('') +
    `<div class="sizes">${Object.keys(A.SIZES)
      .map((k) => {
        const d = { s: 5, m: 8, l: 12 }[k];
        return `<button data-size="${k}" title="${{ s: 'Dünn', m: 'Mittel', l: 'Dick' }[k]}"><i style="width:${d}px;height:${d}px"></i></button>`;
      })
      .join('')}</div>`;
  syncToolbar();
}

function syncToolbar() {
  toolbar.querySelectorAll('[data-tool]').forEach((b) => b.classList.toggle('on', b.dataset.tool === S.tool));
  toolbar.querySelector('.dot').style.background = prefs.color;
  toolbar.querySelector('[data-act="undo"]').disabled = S.shapes.length === 0;
  toolbar.querySelector('[data-act="redo"]').disabled = S.redo.length === 0;
  popover.querySelectorAll('[data-color]').forEach((b) => b.classList.toggle('on', b.dataset.color === prefs.color));
  popover.querySelectorAll('[data-size]').forEach((b) => b.classList.toggle('on', b.dataset.size === prefs.size));
}

toolbar.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.tool) return setTool(b.dataset.tool);
  switch (b.dataset.act) {
    case 'style':
      popover.hidden = !popover.hidden;
      return placeUi();
    case 'undo':
      return undo();
    case 'redo':
      return redo();
    case 'close':
      return cancel();
    case 'redact':
      return redact();
    case 'scroll':
      return finish(ACTION.scroll);
    case 'ocr':
      return finish(ACTION.ocr);
    case 'edit':
      return finish(ACTION.edit);
    case 'pin':
      return finish(ACTION.pin);
    case 'save':
      return finish(ACTION.save);
    case 'copy':
      return finish(ACTION.copy);
  }
});

// Sensible Daten per Texterkennung finden und verpixeln
async function redact() {
  const sel = S.sel;
  if (!sel || S.busy) return;
  const btn = toolbar.querySelector('[data-act="redact"]');
  btn.disabled = true;
  toast('Suche sensible Daten …', 4000);
  try {
    const words = await invoke('ocr_region', { index: MONITOR, x: sel.x, y: sel.y, w: sel.w, h: sel.h });
    const rects = A.findSensitive(words, 3 * S.scale);
    for (const r of rects) {
      const c = clampTo(sel, { x: r.x1, y: r.y1 });
      const d = clampTo(sel, { x: r.x2, y: r.y2 });
      S.shapes.push(A.redactShape({ x1: c.x, y1: c.y, x2: d.x, y2: d.y }));
    }
    S.redo = [];
    syncToolbar();
    render();
    toast(rects.length ? `${rects.length} Stelle${rects.length > 1 ? 'n' : ''} verpixelt` : 'Nichts Sensibles gefunden');
  } catch (err) {
    toast(String(err), 3000);
  } finally {
    btn.disabled = false;
  }
}

popover.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.color) setColor(b.dataset.color);
  if (b.dataset.size) {
    prefs.size = b.dataset.size;
    savePrefs();
    syncToolbar();
  }
});

function setTool(tool) {
  if (S.editing) closeText(true);
  S.tool = tool;
  popover.hidden = true;
  syncToolbar();
  render();
}

function setColor(color) {
  prefs.color = color;
  savePrefs();
  syncToolbar();
  if (S.editing) S.editing.el.style.color = color;
}

const style = () => ({
  color: prefs.color,
  width: A.SIZES[prefs.size] * S.scale,
  font: A.FONTS[prefs.size] * S.scale,
});

function push(shape) {
  S.shapes.push(shape);
  S.redo = [];
  syncToolbar();
  render();
}

function undo() {
  if (S.editing) return closeText(false);
  const s = S.shapes.pop();
  if (s) S.redo.push(s);
  syncToolbar();
  render();
}

function redo() {
  const s = S.redo.pop();
  if (s) S.shapes.push(s);
  syncToolbar();
  render();
}

const nextCounter = () => 1 + S.shapes.filter((s) => s.type === 'counter').length;

// ---------------------------------------------------------------- Maus

const clamp = (v, a, b) => Math.min(Math.max(v, a), b);

function pt(e) {
  const r = S.W / fx.clientWidth;
  return { x: clamp(Math.round(e.clientX * r), 0, S.W), y: clamp(Math.round(e.clientY * r), 0, S.H) };
}

const inside = (r, p) => p.x >= r.x && p.y >= r.y && p.x <= r.x + r.w && p.y <= r.y + r.h;
const clampTo = (r, p) => ({ x: clamp(p.x, r.x, r.x + r.w), y: clamp(p.y, r.y, r.y + r.h) });
const windowAt = (p) => S.windows.find((w) => p.x >= w.x && p.y >= w.y && p.x < w.x + w.w && p.y < w.y + w.h) || null;

function rectFrom(a, b) {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return { x, y, w: Math.max(1, Math.abs(b.x - a.x)), h: Math.max(1, Math.abs(b.y - a.y)) };
}

function hitHandle(p) {
  const tol = 9 * S.scale;
  for (const [name, [x, y]] of Object.entries(handlePoints(S.sel))) {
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
  return rectFrom({ x: clamp(x0, 0, S.W), y: clamp(y0, 0, S.H) }, { x: clamp(x1, 0, S.W), y: clamp(y1, 0, S.H) });
}

function setCursor(p) {
  let c = 'crosshair';
  if (S.sel) {
    if (S.tool === 'select') {
      const h = hitHandle(p);
      c = h ? CURSORS[h] : inside(S.sel, p) ? 'move' : 'crosshair';
    } else if (S.tool === 'text') c = 'text';
  }
  fx.style.cursor = c;
}

fx.addEventListener('pointerdown', (e) => {
  if (!S.ready || S.busy) return;
  popover.hidden = true;
  const p = pt(e);

  if (e.button === 2) {
    if (S.editing) return closeText(false);
    if (S.sel && S.shapes.length === 0) {
      S.sel = null;
      S.tool = 'select';
      syncToolbar();
      return render();
    }
    return cancel();
  }
  if (e.button !== 0) return;
  if (S.editing) return closeText(true);
  fx.setPointerCapture(e.pointerId);

  const sel = S.sel;
  if (!sel) {
    S.drag = { kind: 'new', start: p, moved: false };
    return render();
  }
  if (S.tool === 'select') {
    const h = hitHandle(p);
    if (h) S.drag = { kind: 'resize', handle: h, orig: { ...sel }, start: p };
    else if (inside(sel, p)) S.drag = { kind: 'move', orig: { ...sel }, start: p };
    else if (S.shapes.length === 0) {
      S.sel = null;
      S.drag = { kind: 'new', start: p, moved: false };
    }
    return render();
  }
  const q = clampTo(sel, p);
  if (S.tool === 'text') return openText(q);
  if (S.tool === 'counter') return push(A.makeCounter(q, nextCounter(), style()));
  S.current = A.create(S.tool, q, style());
  S.drag = { kind: 'draw' };
  render();
});

fx.addEventListener('pointermove', (e) => {
  if (!S.ready) return;
  const p = pt(e);
  S.mouse = { p, cx: e.clientX, cy: e.clientY };
  const d = S.drag;
  if (!d) {
    if (!S.sel && S.detect) {
      const w = windowAt(p);
      if (w !== S.hover) {
        S.hover = w;
        render();
      }
    }
    setCursor(p);
    updateLoupe();
    return;
  }
  if (d.kind === 'new') {
    if (!d.moved && Math.abs(p.x - d.start.x) + Math.abs(p.y - d.start.y) > 3) d.moved = true;
    if (d.moved) {
      S.hover = null;
      S.sel = rectFrom(d.start, p);
    }
  } else if (d.kind === 'move') {
    const o = d.orig;
    S.sel = {
      ...o,
      x: clamp(o.x + p.x - d.start.x, 0, S.W - o.w),
      y: clamp(o.y + p.y - d.start.y, 0, S.H - o.h),
    };
  } else if (d.kind === 'resize') {
    S.sel = resizeRect(d.orig, d.handle, p.x - d.start.x, p.y - d.start.y);
  } else if (d.kind === 'draw') {
    A.update(S.current, clampTo(S.sel, p), e.shiftKey);
  }
  updateLoupe();
  render();
});

fx.addEventListener('pointerup', (e) => {
  const d = S.drag;
  S.drag = null;
  if (!d) return;
  if (d.kind === 'new') {
    if (!d.moved) {
      const w = S.detect ? windowAt(pt(e)) : null;
      S.sel = w ? { ...w } : { x: 0, y: 0, w: S.W, h: S.H };
    }
    S.hover = null;
    if (S.sel && (S.sel.w < 2 || S.sel.h < 2)) S.sel = null;
  } else if (d.kind === 'draw') {
    if (S.current && !A.isEmpty(S.current)) push(S.current);
    S.current = null;
  }
  setCursor(pt(e));
  updateLoupe();
  render();
});

fx.addEventListener('dblclick', (e) => {
  if (S.sel && S.tool === 'select' && inside(S.sel, pt(e))) finish(ACTION.copy);
});

document.addEventListener('contextmenu', (e) => e.preventDefault());

// ---------------------------------------------------------------- Lupe

function updateLoupe() {
  const m = S.mouse;
  const want = S.ready && S.magnifier && m && (!S.sel || (S.drag && (S.drag.kind === 'new' || S.drag.kind === 'resize')));
  loupe.hidden = !want;
  if (!want) return;

  const { p, cx, cy } = m;
  const data = bctx.getImageData(p.x - 5, p.y - 5, 11, 11);
  tctx.putImageData(data, 0, 0);
  lctx.imageSmoothingEnabled = false;
  lctx.fillStyle = '#000';
  lctx.fillRect(0, 0, 121, 121);
  lctx.drawImage(tiny, 0, 0, 11, 11, 0, 0, 121, 121);
  lctx.strokeStyle = 'rgba(255,255,255,0.08)';
  lctx.lineWidth = 1;
  lctx.beginPath();
  for (let i = 1; i < 11; i++) {
    lctx.moveTo(i * 11 + 0.5, 0);
    lctx.lineTo(i * 11 + 0.5, 121);
    lctx.moveTo(0, i * 11 + 0.5);
    lctx.lineTo(121, i * 11 + 0.5);
  }
  lctx.stroke();
  lctx.strokeStyle = '#000';
  lctx.strokeRect(54.5, 54.5, 12, 12);
  lctx.strokeStyle = '#fff';
  lctx.strokeRect(55.5, 55.5, 10, 10);

  const i = (5 * 11 + 5) * 4;
  const hex = A.toHex(data.data[i], data.data[i + 1], data.data[i + 2]);
  loupe.querySelector('.swatch').style.background = hex;
  loupe.querySelector('.hex').textContent = hex;
  loupe.querySelector('.pos').textContent = `${p.x}, ${p.y}`;
  loupe.dataset.hex = hex;

  const lw = loupe.offsetWidth;
  const lh = loupe.offsetHeight;
  let left = cx + 22;
  let top = cy + 22;
  if (left + lw > window.innerWidth - 6) left = cx - lw - 22;
  if (top + lh > window.innerHeight - 6) top = cy - lh - 22;
  loupe.style.left = `${left}px`;
  loupe.style.top = `${top}px`;
}

// C = HEX, Shift+C = RGB
async function copyColor(rgb) {
  const m = S.mouse;
  if (!m) return;
  const d = bctx.getImageData(m.p.x, m.p.y, 1, 1).data;
  const value = rgb ? `rgb(${d[0]}, ${d[1]}, ${d[2]})` : A.toHex(d[0], d[1], d[2]);
  try {
    await invoke('copy_text', { text: value });
    toast(`${value} kopiert`);
  } catch (err) {
    toast(`Fehler: ${err}`);
  }
}

// ---------------------------------------------------------------- Text

function openText(p) {
  const st = style();
  const el = document.createElement('textarea');
  el.className = 'text-edit';
  el.spellcheck = false;
  el.rows = 1;
  el.style.left = `${css(p.x)}px`;
  el.style.top = `${css(p.y)}px`;
  el.style.color = st.color;
  el.style.fontSize = `${css(st.font)}px`;
  const grow = () => {
    el.style.width = '0px';
    el.style.height = '0px';
    el.style.width = `${Math.max(40, el.scrollWidth + 4)}px`;
    el.style.height = `${el.scrollHeight}px`;
  };
  el.addEventListener('input', grow);
  document.body.appendChild(el);
  S.editing = { el, x: p.x, y: p.y, style: st };
  grow();
  requestAnimationFrame(() => el.focus());
}

function closeText(commit) {
  const ed = S.editing;
  if (!ed) return;
  S.editing = null;
  const text = ed.el.value.replace(/\s+$/, '');
  ed.el.remove();
  if (commit && text) push(A.makeText({ x: ed.x, y: ed.y }, text, { ...ed.style, color: prefs.color }));
  else render();
}

// ---------------------------------------------------------------- Tastatur

function nudge(key, resize, big) {
  const sel = S.sel;
  if (!sel) return;
  const step = big ? 10 : 1;
  const dx = key === 'ArrowLeft' ? -step : key === 'ArrowRight' ? step : 0;
  const dy = key === 'ArrowUp' ? -step : key === 'ArrowDown' ? step : 0;
  if (resize) {
    sel.w = clamp(sel.w + dx, 1, S.W - sel.x);
    sel.h = clamp(sel.h + dy, 1, S.H - sel.y);
  } else {
    sel.x = clamp(sel.x + dx, 0, S.W - sel.w);
    sel.y = clamp(sel.y + dy, 0, S.H - sel.h);
  }
  render();
}

window.addEventListener('keydown', (e) => {
  if (!S.ready || S.busy) return;
  if (S.editing) {
    if (e.key === 'Escape') {
      e.preventDefault();
      closeText(false);
    } else if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      closeText(true);
    }
    return;
  }
  const key = e.key;
  const lower = key.length === 1 ? key.toLowerCase() : key;
  const ctrl = e.ctrlKey || e.metaKey;

  if (key === 'Escape') {
    e.preventDefault();
    if (!popover.hidden) {
      popover.hidden = true;
      return;
    }
    return cancel();
  }
  if (ctrl) {
    if (lower === 'z') return e.preventDefault(), e.shiftKey ? redo() : undo();
    if (lower === 'y') return e.preventDefault(), redo();
    if (lower === 'c') return e.preventDefault(), finish(ACTION.copy);
    if (lower === 's') return e.preventDefault(), finish(ACTION.save);
    if (lower === 't') return e.preventDefault(), finish(ACTION.pin);
    if (lower === 'e') return e.preventDefault(), finish(ACTION.edit);
    if (lower === 'a') {
      e.preventDefault();
      S.sel = { x: 0, y: 0, w: S.W, h: S.H };
      return render();
    }
    return;
  }
  if (key === 'Enter') return e.preventDefault(), finish(ACTION.copy);
  if (key === 'F3') return e.preventDefault(), finish(ACTION.pin);
  if (key.startsWith('Arrow')) return e.preventDefault(), nudge(key, e.shiftKey, e.altKey);
  if (e.altKey) return;
  if (lower === 'c') return copyColor(e.shiftKey);
  if (lower === 'o') return finish(ACTION.ocr);
  if (lower === 'x') return redact();
  if (/^[1-8]$/.test(key)) return setColor(A.COLORS[Number(key) - 1]);
  const tool = TOOLS.find((t) => t[2].toLowerCase() === lower);
  if (tool && S.sel) setTool(tool[0]);
});

// ---------------------------------------------------------------- Sonstiges

let hintTimer = 0;
function flashHint() {
  hint.classList.add('show');
  clearTimeout(hintTimer);
  hintTimer = setTimeout(() => hint.classList.remove('show'), 2600);
}

function loadPrefs() {
  const fallback = { color: A.COLORS[0], size: 'm' };
  try {
    const p = JSON.parse(localStorage.getItem('snapr.style') || '{}');
    return {
      color: A.COLORS.includes(p.color) ? p.color : fallback.color,
      size: p.size in A.SIZES ? p.size : fallback.size,
    };
  } catch {
    return fallback;
  }
}

function savePrefs() {
  try {
    localStorage.setItem('snapr.style', JSON.stringify(prefs));
  } catch {
    /* egal */
  }
}

buildToolbar();
listen('overlay:open', (e) => open(e.payload));
listen('overlay:reset', () => reset());
invoke('overlay_pending').then(open).catch(() => {});
