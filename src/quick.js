// Quick-Access-Karte: erscheint nach jeder Aufnahme unten rechts.

import { invoke, listen, applyTheme, toImageData } from './shared/tauri.js';
import { icon } from './shared/icons.js';

const card = document.getElementById('card');
const canvas = document.getElementById('img');
const sizeEl = document.getElementById('size');
const statusEl = document.getElementById('status');
const bar = document.querySelector('.progress i');

for (const [act, name] of [['close', 'close'], ['copy', 'copy'], ['save', 'save'], ['edit', 'edit'], ['pin', 'pin'], ['reveal', 'folder']]) {
  document.querySelector(`[data-act="${act}"]`).innerHTML = icon(name);
}

let info = null;
let timer = 0;
let hovering = false;

listen('quick:show', async (e) => {
  info = e.payload;
  applyTheme(info.theme);
  const img = toImageData(await invoke('get_last_image'));
  drawThumb(img);
  sizeEl.textContent = `${info.width} × ${info.height}`;
  setStatus();
  card.classList.remove('show');
  requestAnimationFrame(() => requestAnimationFrame(() => card.classList.add('show')));
  arm();
});

function drawThumb(img) {
  // Auf max. 2x der Anzeigegröße verkleinern: scharf und sparsam
  const max = 640;
  const k = Math.min(1, max / Math.max(img.width, img.height));
  const full = document.createElement('canvas');
  full.width = img.width;
  full.height = img.height;
  full.getContext('2d').putImageData(img, 0, 0);
  canvas.width = Math.max(1, Math.round(img.width * k));
  canvas.height = Math.max(1, Math.round(img.height * k));
  const c = canvas.getContext('2d');
  c.imageSmoothingQuality = 'high';
  c.drawImage(full, 0, 0, canvas.width, canvas.height);

  // In die Vorschaufläche einpassen (Seitenverhältnis bleibt)
  const box = document.querySelector('.thumb');
  const bw = box.clientWidth - 20;
  const bh = box.clientHeight - 20;
  const fit = Math.min(bw / img.width, bh / img.height, 1);
  canvas.style.width = `${Math.max(1, Math.round(img.width * fit))}px`;
  canvas.style.height = `${Math.max(1, Math.round(img.height * fit))}px`;
}

function setStatus() {
  if (info.note) {
    statusEl.textContent = info.note;
    statusEl.className = /fehl|nicht|kein/i.test(info.note) ? '' : 'ok';
    statusEl.title = info.note;
    return;
  }
  const parts = [];
  if (info.copied) parts.push('Kopiert');
  if (info.path) parts.push('Gespeichert');
  statusEl.textContent = parts.length ? `✓ ${parts.join(' · ')}` : 'Bereit';
  statusEl.className = parts.length ? 'ok' : '';
  statusEl.title = info.path || '';
}

function arm() {
  clearTimeout(timer);
  const ms = (info?.seconds || 6) * 1000;
  bar.style.transition = 'none';
  bar.style.transform = 'scaleX(1)';
  if (hovering) return;
  requestAnimationFrame(() => {
    bar.style.transition = `transform ${ms}ms linear`;
    bar.style.transform = 'scaleX(0)';
  });
  timer = setTimeout(hide, ms);
}

function hide() {
  clearTimeout(timer);
  card.classList.remove('show');
  setTimeout(() => invoke('quick_hide'), 220);
}

card.addEventListener('mouseenter', () => {
  hovering = true;
  clearTimeout(timer);
  bar.style.transition = 'none';
  bar.style.transform = 'scaleX(1)';
});
card.addEventListener('mouseleave', () => {
  hovering = false;
  arm();
});

card.addEventListener('click', async (e) => {
  const b = e.target.closest('button');
  const act = b ? b.dataset.act : e.target.closest('.thumb') ? 'pin' : null;
  if (!act || !info) return;
  try {
    switch (act) {
      case 'close':
        return hide();
      case 'copy':
        await invoke('copy_last');
        info.copied = true;
        info.note = null;
        return setStatus();
      case 'save':
        info.path = await invoke('save_last');
        info.note = null;
        return setStatus();
      case 'edit':
        card.classList.remove('show');
        return invoke('edit_last');
      case 'pin':
        card.classList.remove('show');
        return invoke('pin_last');
      case 'reveal':
        return invoke('reveal_last');
    }
  } catch (err) {
    statusEl.textContent = String(err);
    statusEl.className = '';
  }
});

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') hide();
});
