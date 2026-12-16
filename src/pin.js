// Pin: Screenshot als schwebendes Fenster. Ziehen = verschieben, Mausrad = Zoom,
// Strg+Mausrad = Transparenz, Doppelklick/Esc = schließen.

import { invoke, currentWindow, toImageData, toast } from './shared/tauri.js';

const canvas = document.getElementById('img');
const zoomEl = document.getElementById('zoom');
const menu = document.getElementById('menu');
const win = currentWindow();

let base = { w: 0, h: 0 }; // logische Originalgröße
let zoom = 1;
let opacity = 1;
let press = null;
let zoomTimer = 0;

async function init() {
  const img = toImageData(await invoke('pin_image'));
  canvas.width = img.width;
  canvas.height = img.height;
  canvas.getContext('2d').putImageData(img, 0, 0);
  base = { w: window.innerWidth, h: window.innerHeight };
  await invoke('pin_ready');
}

function applyZoom(next) {
  zoom = Math.min(4, Math.max(0.2, next));
  invoke('pin_resize', { width: base.w * zoom, height: base.h * zoom });
  zoomEl.textContent = `${Math.round(zoom * 100)} %`;
  zoomEl.hidden = false;
  clearTimeout(zoomTimer);
  zoomTimer = setTimeout(() => (zoomEl.hidden = true), 900);
}

const close = () => invoke('pin_close');

async function run(act) {
  menu.hidden = true;
  try {
    if (act === 'copy') {
      await invoke('pin_copy');
      toast('Kopiert');
    } else if (act === 'save') {
      await invoke('pin_save');
      toast('Gespeichert');
    } else if (act === 'edit') {
      await invoke('pin_edit');
    } else if (act === 'reset') {
      opacity = 1;
      document.body.style.opacity = '1';
      applyZoom(1);
    } else if (act === 'close') {
      close();
    }
  } catch (err) {
    toast(String(err));
  }
}

canvas.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  menu.hidden = true;
  press = { x: e.screenX, y: e.screenY };
});
canvas.addEventListener('pointermove', (e) => {
  if (!press || !(e.buttons & 1)) return;
  if (Math.abs(e.screenX - press.x) + Math.abs(e.screenY - press.y) > 3) {
    press = null;
    win.startDragging();
  }
});
canvas.addEventListener('pointerup', () => (press = null));
canvas.addEventListener('dblclick', close);

window.addEventListener(
  'wheel',
  (e) => {
    e.preventDefault();
    const dir = e.deltaY < 0 ? 1 : -1;
    if (e.ctrlKey) {
      opacity = Math.min(1, Math.max(0.2, opacity + dir * 0.1));
      document.body.style.opacity = String(opacity);
    } else {
      applyZoom(zoom * (dir > 0 ? 1.1 : 1 / 1.1));
    }
  },
  { passive: false }
);

window.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  menu.hidden = false;
  const mw = menu.offsetWidth;
  const mh = menu.offsetHeight;
  menu.style.left = `${Math.max(4, Math.min(e.clientX, window.innerWidth - mw - 4))}px`;
  menu.style.top = `${Math.max(4, Math.min(e.clientY, window.innerHeight - mh - 4))}px`;
});
menu.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (b) run(b.dataset.act);
});

window.addEventListener('keydown', (e) => {
  const ctrl = e.ctrlKey || e.metaKey;
  if (e.key === 'Escape') return menu.hidden ? close() : (menu.hidden = true);
  if (ctrl && e.key.toLowerCase() === 'c') return run('copy');
  if (ctrl && e.key.toLowerCase() === 's') return e.preventDefault(), run('save');
  if (e.key === '0') return run('reset');
  if (e.key.toLowerCase() === 'e' && !ctrl) return run('edit');
  if (e.key === '+') return applyZoom(zoom * 1.1);
  if (e.key === '-') return applyZoom(zoom / 1.1);
});

window.addEventListener('focus', () => document.body.classList.add('focused'));
window.addEventListener('blur', () => {
  document.body.classList.remove('focused');
  menu.hidden = true;
});

init();
