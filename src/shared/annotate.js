// Annotation-Engine. Formen sind reine Daten in Bild-Pixeln; Zeichnen, Undo und
// Export arbeiten nur auf diesen Daten. Wird von Overlay (und später Editor/Pins) genutzt.

export const COLORS = ['#ff453a', '#ff9f0a', '#ffd60a', '#32d74b', '#0a84ff', '#bf5af2', '#ffffff', '#1c1c1e'];
export const SIZES = { s: 2.5, m: 4, l: 7 }; // Strichstärke in CSS-Pixeln
export const FONTS = { s: 16, m: 22, l: 32 }; // Schriftgröße in CSS-Pixeln
export const FONT_FAMILY = '"Segoe UI Variable Text", "Segoe UI", Inter, system-ui, sans-serif';

export function create(tool, p, st) {
  switch (tool) {
    case 'pen':
      return { type: 'pen', points: [[p.x, p.y]], color: st.color, width: st.width };
    case 'marker':
      return { type: 'marker', points: [[p.x, p.y]], color: st.color, width: st.width * 4.5 };
    case 'pixelate':
      return { type: 'pixelate', x1: p.x, y1: p.y, x2: p.x, y2: p.y, block: Math.max(6, Math.round(st.width * 2.6)) };
    default:
      return { type: tool, x1: p.x, y1: p.y, x2: p.x, y2: p.y, color: st.color, width: st.width };
  }
}

export const makeText = (p, text, st) => ({ type: 'text', x: p.x, y: p.y, text, color: st.color, size: st.font });
export const makeCounter = (p, n, st) => ({ type: 'counter', x: p.x, y: p.y, n, color: st.color, r: st.font * 0.72 });

/** Shift: Quadrat/Kreis bzw. 45°-Schritte */
export function update(s, p, shift) {
  if (s.points) {
    const last = s.points[s.points.length - 1];
    if (Math.hypot(p.x - last[0], p.y - last[1]) >= 1.5) s.points.push([p.x, p.y]);
    return;
  }
  let { x, y } = p;
  if (shift) {
    const dx = x - s.x1;
    const dy = y - s.y1;
    if (s.type === 'arrow' || s.type === 'line') {
      const step = Math.PI / 4;
      const ang = Math.round(Math.atan2(dy, dx) / step) * step;
      const len = Math.hypot(dx, dy);
      x = s.x1 + Math.cos(ang) * len;
      y = s.y1 + Math.sin(ang) * len;
    } else {
      const m = Math.max(Math.abs(dx), Math.abs(dy));
      x = s.x1 + Math.sign(dx || 1) * m;
      y = s.y1 + Math.sign(dy || 1) * m;
    }
  }
  s.x2 = x;
  s.y2 = y;
}

export function isEmpty(s) {
  if (s.points) return s.points.length < 2;
  return Math.abs(s.x2 - s.x1) < 3 && Math.abs(s.y2 - s.y1) < 3;
}

export function drawShapes(ctx, shapes, source) {
  for (const s of shapes) drawShape(ctx, s, source);
}

export function drawShape(ctx, s, source) {
  ctx.save();
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  switch (s.type) {
    case 'rect': {
      const r = norm(s);
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.width;
      ctx.beginPath();
      ctx.roundRect(r.x, r.y, r.w, r.h, Math.min(s.width * 1.4, r.w / 2, r.h / 2));
      ctx.stroke();
      break;
    }
    case 'ellipse': {
      const r = norm(s);
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.width;
      ctx.beginPath();
      ctx.ellipse(r.x + r.w / 2, r.y + r.h / 2, r.w / 2, r.h / 2, 0, 0, Math.PI * 2);
      ctx.stroke();
      break;
    }
    case 'line':
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.width;
      ctx.beginPath();
      ctx.moveTo(s.x1, s.y1);
      ctx.lineTo(s.x2, s.y2);
      ctx.stroke();
      break;
    case 'arrow':
      drawArrow(ctx, s);
      break;
    case 'pen':
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.width;
      tracePath(ctx, s.points);
      ctx.stroke();
      break;
    case 'marker':
      ctx.globalAlpha = 0.38;
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.width;
      ctx.lineCap = 'butt';
      tracePath(ctx, s.points);
      ctx.stroke();
      break;
    case 'pixelate':
      pixelate(ctx, s, source);
      break;
    case 'text':
      drawText(ctx, s);
      break;
    case 'counter':
      drawCounter(ctx, s);
      break;
  }
  ctx.restore();
}

// ---------------------------------------------------------------- intern

function norm(s) {
  return {
    x: Math.min(s.x1, s.x2),
    y: Math.min(s.y1, s.y2),
    w: Math.abs(s.x2 - s.x1),
    h: Math.abs(s.y2 - s.y1),
  };
}

function drawArrow(ctx, s) {
  const { x1, y1, x2, y2, width: w } = s;
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy);
  if (len < 1) return;
  const ux = dx / len;
  const uy = dy / len;
  const head = Math.min(len * 0.55, w * 3.4 + 10);
  const half = head * 0.6;
  const bx = x2 - ux * head;
  const by = y2 - uy * head;
  ctx.strokeStyle = s.color;
  ctx.fillStyle = s.color;
  ctx.lineWidth = w;
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x2 - ux * head * 0.6, y2 - uy * head * 0.6);
  ctx.stroke();
  ctx.beginPath();
  ctx.moveTo(x2, y2);
  ctx.lineTo(bx - uy * half, by + ux * half);
  ctx.lineTo(bx + uy * half, by - ux * half);
  ctx.closePath();
  ctx.lineWidth = Math.max(1, w * 0.5);
  ctx.fill();
  ctx.stroke();
}

function tracePath(ctx, pts) {
  ctx.beginPath();
  ctx.moveTo(pts[0][0], pts[0][1]);
  if (pts.length < 3) {
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
    return;
  }
  for (let i = 1; i < pts.length - 1; i++) {
    const mx = (pts[i][0] + pts[i + 1][0]) / 2;
    const my = (pts[i][1] + pts[i + 1][1]) / 2;
    ctx.quadraticCurveTo(pts[i][0], pts[i][1], mx, my);
  }
  const last = pts[pts.length - 1];
  ctx.lineTo(last[0], last[1]);
}

let scratch = null;
function pixelate(ctx, s, source) {
  if (!source) return;
  const r = norm(s);
  if (r.w < 2 || r.h < 2) return;
  const tw = Math.max(1, Math.ceil(r.w / s.block));
  const th = Math.max(1, Math.ceil(r.h / s.block));
  scratch ||= document.createElement('canvas');
  scratch.width = tw;
  scratch.height = th;
  const t = scratch.getContext('2d');
  t.imageSmoothingEnabled = true;
  t.imageSmoothingQuality = 'medium';
  t.drawImage(source, r.x, r.y, r.w, r.h, 0, 0, tw, th);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(scratch, 0, 0, tw, th, r.x, r.y, r.w, r.h);
}

function drawText(ctx, s) {
  ctx.font = `600 ${s.size}px ${FONT_FAMILY}`;
  ctx.textBaseline = 'top';
  const lh = s.size * 1.25;
  ctx.lineWidth = Math.max(2, s.size * 0.16);
  ctx.strokeStyle = isLight(s.color) ? 'rgba(0,0,0,0.55)' : 'rgba(255,255,255,0.92)';
  ctx.fillStyle = s.color;
  s.text.split('\n').forEach((line, i) => {
    ctx.strokeText(line, s.x, s.y + i * lh);
    ctx.fillText(line, s.x, s.y + i * lh);
  });
}

function drawCounter(ctx, s) {
  ctx.beginPath();
  ctx.arc(s.x, s.y, s.r, 0, Math.PI * 2);
  ctx.fillStyle = s.color;
  ctx.shadowColor = 'rgba(0,0,0,0.28)';
  ctx.shadowBlur = s.r * 0.45;
  ctx.shadowOffsetY = s.r * 0.08;
  ctx.fill();
  ctx.shadowColor = 'transparent';
  ctx.fillStyle = isLight(s.color) ? '#16171a' : '#ffffff';
  ctx.font = `700 ${Math.round(s.r * 1.1)}px ${FONT_FAMILY}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(String(s.n), s.x, s.y + s.r * 0.05);
}

export function isLight(hex) {
  const v = parseInt(hex.slice(1), 16);
  const r = (v >> 16) & 255;
  const g = (v >> 8) & 255;
  const b = v & 255;
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 > 0.62;
}

export const toHex = (r, g, b) => '#' + [r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('').toUpperCase();

// ---------------------------------------------------------------- Sensible Daten

const SENSITIVE = [
  /[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}/gi, // E-Mail
  /\b(?:\d{1,3}\.){3}\d{1,3}\b/g, // IPv4
  /\b[A-Z]{2}\d{2}(?:\s?[A-Z0-9]{4}){3,7}(?:\s?[A-Z0-9]{1,3})?\b/g, // IBAN
  /(?:\+|\b00)\d{1,3}[\s/-]?\(?\d{1,5}\)?(?:[\s/-]?\d{2,}){2,}/g, // Telefon international
  /\b0\d{2,5}[\s/-]?\d{3,}(?:[\s-]?\d{2,})*\b/g, // Telefon national
  /\b(?:\d[ -]?){13,19}\b/g, // Kartennummer
  /\b(?:sk|pk|rk|ghp|gho|github_pat|xox[abpr]|AKIA)[-_A-Za-z0-9]{10,}\b/g, // API-Schlüssel
  /\b[A-Za-z0-9+/_-]{32,}={0,2}(?=\s|$)/g, // lange Tokens
];

/**
 * Aus OCR-Wörtern (mit `line`) die Rechtecke sensibler Stellen bestimmen.
 * Treffer werden zeilenweise gesucht, damit z. B. IBANs in Vierergruppen erkannt werden.
 */
export function findSensitive(words, pad = 3) {
  const lines = new Map();
  for (const w of words) {
    if (!lines.has(w.line)) lines.set(w.line, []);
    lines.get(w.line).push(w);
  }
  const rects = [];
  for (const list of lines.values()) {
    list.sort((a, b) => a.x - b.x);
    let text = '';
    const spans = list.map((w) => {
      const start = text.length;
      text += w.text + ' ';
      return [start, start + w.text.length];
    });
    const hit = new Set();
    for (const re of SENSITIVE) {
      re.lastIndex = 0;
      for (const m of text.matchAll(re)) {
        const a = m.index;
        const b = a + m[0].length;
        spans.forEach(([s, e], i) => {
          if (s < b && e > a) hit.add(i);
        });
      }
    }
    // benachbarte Treffer derselben Zeile zu einem Rechteck verbinden
    let cur = null;
    list.forEach((w, i) => {
      if (!hit.has(i)) {
        if (cur) rects.push(cur);
        cur = null;
        return;
      }
      const r = { x1: w.x - pad, y1: w.y - pad, x2: w.x + w.w + pad, y2: w.y + w.h + pad };
      if (cur) {
        cur.x2 = Math.max(cur.x2, r.x2);
        cur.y1 = Math.min(cur.y1, r.y1);
        cur.y2 = Math.max(cur.y2, r.y2);
      } else cur = r;
    });
    if (cur) rects.push(cur);
  }
  return rects;
}

export const redactShape = (r, scale = 1) => ({
  type: 'pixelate',
  x1: Math.round(r.x1),
  y1: Math.round(r.y1),
  x2: Math.round(r.x2),
  y2: Math.round(r.y2),
  block: Math.max(5, Math.round(Math.min(r.y2 - r.y1, 40) / 3) * scale),
});
