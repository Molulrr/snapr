// Verlauf: alle Screenshots mit Suche (inkl. erkanntem Text), Favoriten und Aktionen.

import { invoke, listen, applyTheme, toast, tooltips } from './shared/tauri.js';
import { icon } from './shared/icons.js';

const $ = (s) => document.querySelector(s);
const grid = $('#grid');
const empty = $('#empty');
const q = $('#q');
const thumbs = new Map(); // id -> Blob-URL
let favorites = false;
let items = [];

document.querySelectorAll('[data-icon]').forEach((el) => (el.outerHTML = icon(el.dataset.icon)));

// ---------------------------------------------------------------- Laden

async function load() {
  items = await invoke('history_list', { query: q.value, favorites });
  render();
}

function render() {
  $('#count').textContent = `${items.length} ${items.length === 1 ? 'Screenshot' : 'Screenshots'}`;
  empty.hidden = items.length > 0;
  if (!items.length && (q.value || favorites)) {
    empty.querySelector('strong').textContent = 'Nichts gefunden';
    empty.querySelector('span').textContent = 'Andere Suchbegriffe probieren oder den Filter zurücksetzen.';
  } else {
    empty.querySelector('strong').textContent = 'Noch keine Screenshots';
    empty.querySelector('span').innerHTML = 'Drücke <kbd>Druck</kbd> oder klicke aufs Tray-Icon – jede Aufnahme landet hier.';
  }
  grid.innerHTML = items
    .map(
      (it, i) => `
      <article class="card" data-id="${it.id}" style="animation-delay:${Math.min(i, 20) * 18}ms" tabindex="0">
        <div class="thumb">
          <img alt="" />
          <div class="actions">
            <button class="ibtn" data-act="copy" data-tip="Bild kopieren">${icon('copy')}</button>
            ${it.text ? `<button class="ibtn" data-act="text" data-tip="Erkannten Text kopieren">${icon('ocr')}</button>` : ''}
            <button class="ibtn" data-act="edit" data-tip="Bearbeiten">${icon('edit')}</button>
            <button class="ibtn" data-act="pin" data-tip="Anpinnen">${icon('pin')}</button>
            <button class="ibtn" data-act="reveal" data-tip="${it.path ? 'Im Ordner zeigen' : 'Speichern & im Ordner zeigen'}">${icon('folder')}</button>
            <button class="ibtn del" data-act="delete" data-tip="Löschen">${icon('trash')}</button>
          </div>
        </div>
        <div class="meta">
          <div>
            <strong>${when(it.created)}</strong>
            <span title="${escapeHtml(it.text)}">${it.width} × ${it.height}${it.text ? ' · ' + escapeHtml(it.text.replace(/\s+/g, ' ').slice(0, 60)) : ''}</span>
          </div>
          <button class="ibtn star ${it.favorite ? 'on' : ''}" data-act="fav" data-tip="Favorit">${icon('star')}</button>
        </div>
      </article>`
    )
    .join('');
  grid.querySelectorAll('.card').forEach((card) => observer.observe(card));
}

// Vorschaubilder erst laden, wenn sie sichtbar werden
const observer = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      observer.unobserve(entry.target);
      loadThumb(entry.target);
    }
  },
  { root: document.querySelector('main'), rootMargin: '200px' }
);

async function loadThumb(card) {
  const id = card.dataset.id;
  const img = card.querySelector('img');
  try {
    if (!thumbs.has(id)) {
      const buf = await invoke('history_thumb', { id });
      thumbs.set(id, URL.createObjectURL(new Blob([buf], { type: 'image/jpeg' })));
    }
    img.onload = () => img.classList.add('loaded');
    img.src = thumbs.get(id);
  } catch {
    /* Vorschau fehlt */
  }
}

// ---------------------------------------------------------------- Aktionen

grid.addEventListener('click', async (e) => {
  const card = e.target.closest('.card');
  if (!card) return;
  const id = card.dataset.id;
  const act = e.target.closest('[data-act]')?.dataset.act || 'edit';
  try {
    switch (act) {
      case 'copy':
        await invoke('history_copy', { id });
        return toast('Bild kopiert');
      case 'text': {
        const n = await invoke('history_copy_text', { id });
        return toast(`Text kopiert · ${n} Zeichen`);
      }
      case 'edit':
        return invoke('history_edit', { id });
      case 'pin':
        return invoke('history_pin', { id });
      case 'reveal':
        return invoke('history_reveal', { id });
      case 'fav': {
        const it = items.find((i) => i.id === id);
        it.favorite = !it.favorite;
        await invoke('history_favorite', { id, value: it.favorite });
        if (favorites && !it.favorite) return load();
        return e.target.closest('.star').classList.toggle('on', it.favorite);
      }
      case 'delete':
        card.style.transition = 'opacity 150ms, transform 150ms';
        card.style.opacity = '0';
        card.style.transform = 'scale(0.96)';
        await invoke('history_delete', { id });
        URL.revokeObjectURL(thumbs.get(id));
        thumbs.delete(id);
        return;
    }
  } catch (err) {
    toast(String(err), 3000);
  }
});

grid.addEventListener('keydown', (e) => {
  const card = e.target.closest('.card');
  if (!card || e.target !== card) return;
  if (e.key === 'Enter') invoke('history_edit', { id: card.dataset.id });
  if (e.key === 'Delete') card.querySelector('[data-act="delete"]').click();
});

let searchTimer = 0;
q.addEventListener('input', () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(load, 140);
});
$('#filter').addEventListener('click', (e) => {
  const b = e.target.closest('[data-f]');
  if (!b) return;
  favorites = b.dataset.f === 'fav';
  document.querySelectorAll('#filter button').forEach((x) => x.classList.toggle('on', x === b));
  load();
});

$('#clear').addEventListener('click', () => $('#confirm').showModal());
$('#confirm').addEventListener('close', async () => {
  if ($('#confirm').returnValue !== 'ok') return;
  await invoke('history_clear', { keepFavorites: $('#keepFav').checked });
  toast('Verlauf geleert');
});

window.addEventListener('keydown', (e) => {
  if ((e.ctrlKey && e.key.toLowerCase() === 'f') || (e.key === '/' && document.activeElement !== q)) {
    e.preventDefault();
    q.focus();
  }
});

// ---------------------------------------------------------------- Hilfen

function when(iso) {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const today = new Date();
  const y = new Date(today);
  y.setDate(today.getDate() - 1);
  const time = d.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === today.toDateString()) return `Heute, ${time}`;
  if (d.toDateString() === y.toDateString()) return `Gestern, ${time}`;
  return `${d.toLocaleDateString('de-DE', { day: '2-digit', month: 'short', year: 'numeric' })}, ${time}`;
}

const escapeHtml = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

// ---------------------------------------------------------------- Start

(async () => {
  try {
    const cfg = await invoke('get_settings');
    applyTheme(cfg.settings.theme, cfg.settings.accent);
  } catch {
    /* Standard */
  }
  await load();
  listen('history:changed', () => load());
  tooltips(document);
  await invoke('window_ready');
  q.focus();
})();
