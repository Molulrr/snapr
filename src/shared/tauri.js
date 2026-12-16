// Einzige Stelle, an der die UI mit dem Rust-Kern spricht.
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

export function applyTheme(theme) {
  const root = document.documentElement;
  if (theme === 'light' || theme === 'dark') root.dataset.theme = theme;
  else delete root.dataset.theme;
}

let toastTimer = 0;
export function toast(message, ms = 1600) {
  let el = document.querySelector('.toast');
  if (!el) {
    el = document.createElement('div');
    el.className = 'toast';
    document.body.appendChild(el);
  }
  el.textContent = message;
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), ms);
}
