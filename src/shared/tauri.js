// Einzige Stelle, an der die UI mit dem Rust-Kern spricht – plus kleine UI-Helfer.
const T = window.__TAURI__;

export const invoke = (cmd, args) => T.core.invoke(cmd, args);
export const listen = (event, handler) => T.event.listen(event, handler);
export const currentWindow = () => T.window.getCurrentWindow();
export const windowLabel = () => currentWindow().label;

/** Binärantwort [breite u32][höhe u32][rgba] -> ImageData */
export function toImageData(buffer) {
  const buf = buffer instanceof ArrayBuffer ? buffer : new Uint8Array(buffer).buffer;
  const dv = new DataView(buf);
  const w = dv.getUint32(0, true);
  const h = dv.getUint32(4, true);
  return new ImageData(new Uint8ClampedArray(buf, 8, w * h * 4), w, h);
}

export const ACCENTS = {
  iris: { name: 'Iris', color: '#6e5bff' },
  ocean: { name: 'Ozean', color: '#2f7bff' },
  mint: { name: 'Minze', color: '#10a37f' },
  amber: { name: 'Bernstein', color: '#e08a00' },
  coral: { name: 'Koralle', color: '#e5484d' },
  graphite: { name: 'Graphit', color: '#5f6b7a' },
};

export function applyTheme(theme, accent) {
  const root = document.documentElement;
  if (theme === 'light' || theme === 'dark') root.dataset.theme = theme;
  else delete root.dataset.theme;
  if (accent && accent in ACCENTS && accent !== 'iris') root.dataset.accent = accent;
  else delete root.dataset.accent;
}

let toastTimer = 0;
export function toast(message, ms = 1800) {
  let el = document.querySelector('.toast');
  if (!el) {
    el = document.createElement('div');
    el.className = 'toast';
    el.setAttribute('role', 'status');
    document.body.appendChild(el);
  }
  el.textContent = message;
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), ms);
}

/** Tooltips für alle Elemente mit data-tip (und optional data-key) unterhalb von root. */
export function tooltips(root = document, { placement = 'auto' } = {}) {
  const tip = document.createElement('div');
  tip.className = 'tip';
  document.body.appendChild(tip);
  let timer = 0;
  let current = null;

  const hide = () => {
    clearTimeout(timer);
    current = null;
    tip.classList.remove('show');
  };
  root.addEventListener('pointerover', (e) => {
    const el = e.target.closest('[data-tip]');
    if (!el || el === current) return;
    hide();
    current = el;
    timer = setTimeout(() => {
      const keys = (el.dataset.key || '').split(' ').filter(Boolean);
      tip.innerHTML = `<span>${el.dataset.tip}</span>${keys.map((k) => `<kbd>${k}</kbd>`).join('')}`;
      const r = el.getBoundingClientRect();
      const tw = tip.offsetWidth;
      const th = tip.offsetHeight;
      const below = placement === 'below' || (placement === 'auto' && r.top < th + 16);
      const top = below ? r.bottom + 8 : r.top - th - 8;
      const left = Math.min(Math.max(6, r.left + r.width / 2 - tw / 2), window.innerWidth - tw - 6);
      tip.style.left = `${left}px`;
      tip.style.top = `${top}px`;
      tip.classList.add('show');
    }, 380);
  });
  root.addEventListener('pointerout', (e) => {
    if (current && !current.contains(e.relatedTarget)) hide();
  });
  root.addEventListener('pointerdown', hide);
  return hide;
}
