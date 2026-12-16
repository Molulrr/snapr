// Einstellungsfenster. Jede Änderung wird sofort gespeichert und angewendet.

import { invoke, applyTheme, toast, tooltips, ACCENTS } from './shared/tauri.js';
import { icon } from './shared/icons.js';

const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
let settings = {};

// ---------------------------------------------------------------- Laden

async function init() {
  document.querySelectorAll('[data-icon]').forEach((el) => (el.outerHTML = icon(el.dataset.icon)));
  $$('[data-clear]').forEach((b) => (b.innerHTML = icon('close')));

  const view = await invoke('get_settings');
  settings = view.settings;
  $('#version').textContent = `Version ${view.version}`;
  $('#version2').textContent = view.version;
  showDir(view.effectiveSaveDir);
  applyTheme(settings.theme, settings.accent);
  $('#accents').innerHTML = Object.entries(ACCENTS)
    .map(([id, a]) => `<button class="sw" data-accent="${id}" style="--c:${a.color}" data-tip="${a.name}" aria-label="${a.name}"></button>`)
    .join('');
  tooltips(document, { placement: 'auto' });
  render();
  await refreshScreenclip();
  await invoke('window_ready');
}

function render() {
  $$('input.switch[data-key]').forEach((el) => (el.checked = !!settings[el.dataset.key]));
  $$('.seg[data-key]').forEach((seg) =>
    seg.querySelectorAll('button').forEach((b) => b.classList.toggle('on', b.dataset.value === settings[seg.dataset.key]))
  );
  $$('input[type=range][data-key]').forEach((el) => {
    el.value = settings[el.dataset.key];
    $(`[data-out="${el.dataset.key}"]`).textContent = `${settings[el.dataset.key]}${el.dataset.unit || ''}`;
  });
  $('#qualityRow').hidden = settings.format !== 'jpg';
  $$('[data-accent]').forEach((b) => b.classList.toggle('on', b.dataset.accent === (settings.accent || 'iris')));
  $$('.hotkey[data-key]').forEach((b) => {
    if (!b.classList.contains('rec')) b.innerHTML = keysHtml(settings[b.dataset.key]);
  });
  renderWorkflows();
}

async function save() {
  try {
    const errors = await invoke('set_settings', { settings });
    const show = (box, list) => {
      box.hidden = list.length === 0;
      box.innerHTML = list.map((e) => `<div>${escapeHtml(e)}</div>`).join('');
    };
    show($('#hkErrors'), errors.filter((e) => !e.startsWith('Workflow')));
    show($('#wfErrors'), errors.filter((e) => e.startsWith('Workflow')));
  } catch (err) {
    toast(`Speichern fehlgeschlagen: ${err}`);
  }
}

function set(key, value) {
  settings[key] = value;
  if (key === 'theme' || key === 'accent') applyTheme(settings.theme, settings.accent);
  render();
  save();
}

// ---------------------------------------------------------------- Navigation

$$('.nav').forEach((b) =>
  b.addEventListener('click', () => {
    $$('.nav').forEach((n) => n.classList.toggle('on', n === b));
    $$('section[data-page]').forEach((s) => (s.hidden = s.dataset.page !== b.dataset.page));
  })
);

// ---------------------------------------------------------------- Bedienelemente

$$('input.switch[data-key]').forEach((el) => el.addEventListener('change', () => set(el.dataset.key, el.checked)));
$$('.seg[data-key]').forEach((seg) =>
  seg.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) set(seg.dataset.key, b.dataset.value);
  })
);
$$('input[type=range][data-key]').forEach((el) => {
  el.addEventListener('input', () => ($(`[data-out="${el.dataset.key}"]`).textContent = `${el.value}${el.dataset.unit || ''}`));
  el.addEventListener('change', () => set(el.dataset.key, Number(el.value)));
});

$('#accents').addEventListener('click', (e) => {
  const b = e.target.closest('[data-accent]');
  if (b) set('accent', b.dataset.accent);
});

function showDir(dir) {
  $$('.saveDir').forEach((el) => (el.textContent = dir));
}

$('#openHistory').addEventListener('click', () => invoke('open_history'));
$('#clearHistory').addEventListener('click', async () => {
  await invoke('history_clear', { keepFavorites: true });
  toast('Verlauf geleert – Favoriten behalten');
});

// ---------------------------------------------------------------- Workflows

const MODES = [
  ['region', 'Bereich'],
  ['fullscreen', 'Bildschirm'],
  ['window', 'Aktives Fenster'],
  ['last', 'Letzter Bereich'],
];
const ACTIONS = [
  ['copy', 'Kopieren'],
  ['save', 'Speichern'],
  ['pin', 'Anpinnen'],
  ['edit', 'Editor'],
  ['ocr', 'Text erkennen'],
];

function renderWorkflows() {
  const box = $('#workflows');
  if (box.contains(document.activeElement) && document.activeElement.type === 'text') return; // Tippen nicht stören
  box.innerHTML = settings.workflows
    .map(
      (wf, i) => `
      <div class="group wf ${wf.enabled ? '' : 'off'}" data-i="${i}">
        <div class="head">
          <input type="text" value="${escapeHtml(wf.name)}" data-field="name" maxlength="40" />
          <input type="checkbox" class="switch" data-field="enabled" ${wf.enabled ? 'checked' : ''} data-tip="Aktiv" />
          <button class="ibtn" data-wf-del data-tip="Workflow löschen">${icon('trash')}</button>
        </div>
        <div class="row">
          <div><b>Tastenkürzel</b></div>
          <div class="hk-wrap"><button class="hotkey" data-wf="${i}">${keysHtml(wf.hotkey)}</button><button class="ibtn clear" data-wf-clear data-tip="Entfernen">${icon('close')}</button></div>
        </div>
        <div class="row">
          <div><b>Aufnahme</b></div>
          <div class="seg">${MODES.map(([v, l]) => `<button data-mode="${v}" class="${wf.mode === v ? 'on' : ''}">${l}</button>`).join('')}</div>
        </div>
        <div class="row">
          <div><b>Danach</b><small>Mehrere möglich. „Text erkennen“ kopiert den Text statt des Bildes.</small></div>
          <div class="chips">${ACTIONS.map(([k, l]) => `<button class="chip ${wf[k] ? 'on' : ''}" data-flag="${k}">${l}</button>`).join('')}</div>
        </div>
      </div>`
    )
    .join('');
}

$('#workflows').addEventListener('click', (e) => {
  const card = e.target.closest('.wf');
  if (!card) return;
  const wf = settings.workflows[Number(card.dataset.i)];
  const t = e.target.closest('button');
  if (!t) return;
  if (t.dataset.mode) wf.mode = t.dataset.mode;
  else if (t.dataset.flag) wf[t.dataset.flag] = !wf[t.dataset.flag];
  else if ('wfDel' in t.dataset) settings.workflows.splice(Number(card.dataset.i), 1);
  else if ('wfClear' in t.dataset) wf.hotkey = '';
  else if (t.dataset.wf !== undefined) return startRecording(t);
  else return;
  render();
  save();
});
$('#workflows').addEventListener('change', (e) => {
  const card = e.target.closest('.wf');
  const field = e.target.dataset.field;
  if (!card || !field) return;
  const wf = settings.workflows[Number(card.dataset.i)];
  wf[field] = e.target.type === 'checkbox' ? e.target.checked : e.target.value.trim() || 'Workflow';
  e.target.blur();
  render();
  save();
});
$('#workflows').addEventListener('keydown', (e) => {
  if (e.key === 'Enter' && e.target.dataset.field === 'name') e.target.blur();
});
$('#addWf').addEventListener('click', () => {
  settings.workflows.push({
    id: `wf-${Date.now()}`,
    name: 'Neuer Workflow',
    enabled: true,
    hotkey: '',
    mode: 'region',
    copy: true,
    save: false,
    pin: false,
    edit: false,
    ocr: false,
  });
  render();
  save();
});

$$('[data-pick-dir]').forEach((b) =>
  b.addEventListener('click', async () => {
    const dir = await invoke('pick_folder');
    if (dir) {
      showDir(dir);
      set('saveDir', dir);
    }
  })
);
$$('[data-open-dir]').forEach((b) => b.addEventListener('click', () => invoke('open_save_folder')));
$('#resetDir').addEventListener('click', async () => {
  settings.saveDir = null;
  await save();
  const view = await invoke('get_settings');
  showDir(view.effectiveSaveDir);
});
$('#openKeyboard').addEventListener('click', () => invoke('open_windows_settings', { page: 'ms-settings:easeofaccess-keyboard' }));

// ---------------------------------------------------------------- Win+Shift+S

async function refreshScreenclip() {
  const st = await invoke('screenclip_status');
  const badge = $('#clipBadge');
  if (!st.supported) {
    badge.textContent = 'Nur Windows';
    $('#clipOn').disabled = $('#clipOff').disabled = true;
    return;
  }
  badge.textContent = st.isDefault ? 'Eingetragen' : st.registered ? 'Auswahl in Windows offen' : 'Nicht eingetragen';
  badge.className = `badge ${st.isDefault ? 'ok' : ''}`;
  $('#clipOff').disabled = !st.registered && !st.isDefault;
}

$('#clipOn').addEventListener('click', async () => {
  try {
    await invoke('screenclip_enable');
    toast('Wähle in den Windows-Einstellungen „Snapr“ für MS-SCREENCLIP', 3600);
  } catch (err) {
    toast(String(err));
  }
  refreshScreenclip();
});
$('#clipOff').addEventListener('click', async () => {
  try {
    await invoke('screenclip_disable');
    toast('Wähle in den Windows-Einstellungen wieder das Snipping Tool', 3600);
  } catch (err) {
    toast(String(err));
  }
  refreshScreenclip();
});
window.addEventListener('focus', () => refreshScreenclip().catch(() => {}));

// ---------------------------------------------------------------- Tastenkürzel aufnehmen

const LABEL = { Ctrl: 'Strg', Shift: 'Shift', Alt: 'Alt', Super: 'Win', PrintScreen: 'Druck', Space: 'Leertaste' };
let recording = null;

function keysHtml(accel) {
  if (!accel) return '<span class="empty">Nicht belegt</span>';
  return accel
    .split('+')
    .map((k) => `<kbd>${LABEL[k] || k}</kbd>`)
    .join('');
}

function keyName(code) {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code;
  if (/^Numpad\d$/.test(code)) return code;
  return ['PrintScreen', 'Space', 'Insert', 'Home', 'End', 'PageUp', 'PageDown', 'Pause', 'ScrollLock'].includes(code)
    ? code
    : null;
}

function startRecording(btn) {
  stopRecording();
  recording = btn;
  btn.classList.add('rec');
  btn.innerHTML = 'Tasten drücken …';
}

function stopRecording() {
  if (!recording) return;
  recording.classList.remove('rec');
  recording = null;
  render();
}

function capture(e) {
  if (!recording) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.key === 'Escape') return stopRecording();
  const key = keyName(e.code);
  if (!key) return;
  const mods = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Super');
  const combo = [...mods, key].join('+');
  const target = recording;
  stopRecording();
  if (target.dataset.wf !== undefined) {
    settings.workflows[Number(target.dataset.wf)].hotkey = combo;
    render();
    save();
  } else {
    set(target.dataset.key, combo);
  }
}

$$('.hotkey[data-key]').forEach((b) => b.addEventListener('click', () => startRecording(b)));
$$('[data-clear]').forEach((b) => b.addEventListener('click', () => set(b.dataset.clear, '')));
window.addEventListener('keydown', capture, true);
// Die Druck-Taste meldet Windows oft nur beim Loslassen
window.addEventListener('keyup', (e) => e.code === 'PrintScreen' && capture(e), true);
window.addEventListener('blur', stopRecording);

const escapeHtml = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

init();
