// Akita Shell WebView2 UI
const ICONS = {
  chevron: '<path d="m6 9 6 6 6-6"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  bell: '<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>',
  sliders: '<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>',
  music: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>',
  play: '<path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5z" fill="currentColor" stroke="none"/>',
  pause: '<rect x="6" y="4" width="4" height="16" rx="1.2" fill="currentColor" stroke="none"/><rect x="14" y="4" width="4" height="16" rx="1.2" fill="currentColor" stroke="none"/>',
  prev: '<path d="M19 20 9 12l10-8v16z" fill="currentColor" stroke="none"/><path d="M5 19V5"/>',
  next: '<path d="m5 4 10 8-10 8V4z" fill="currentColor" stroke="none"/><path d="M19 5v14"/>',
  vol: '<path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07M19.07 4.93a10 10 0 0 1 0 14.14"/>',
  volx: '<path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="m22 9-6 6M16 9l6 6"/>',
  shot: '<path d="M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2"/><circle cx="12" cy="12" r="3"/>',
  moon: '<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9z"/>',
  folder: '<path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2z"/>',
  chart: '<path d="M3 3v18h18"/><path d="m19 9-5 5-4-4-3 3"/>',
  term: '<path d="m4 17 6-6-6-6M12 19h8"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  home: '<path d="m3 10 9-7 9 7v10a2 2 0 0 1-2 2h-4v-7H9v7H5a2 2 0 0 1-2-2z"/>',
  cpu: '<rect x="5" y="5" width="14" height="14" rx="2"/><rect x="9" y="9" width="6" height="6" rx="1"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>',
  speaker: '<rect x="5" y="2" width="14" height="20" rx="2"/><circle cx="12" cy="14" r="4"/><path d="M12 6h.01"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  bot: '<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2M20 14h2M15 13v2M9 13v2"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  spark: '<path d="M12 3v4M12 17v4M3 12h4M17 12h4M6.3 6.3l2.5 2.5M15.2 15.2l2.5 2.5M6.3 17.7l2.5-2.5M15.2 8.8l2.5-2.5"/>',
};

function icon(name) {
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] || ''}</svg>`;
}
function hydrateIcons(root = document) {
  root.querySelectorAll('i[data-icon]').forEach((el) => {
    if (el.dataset.drawn === el.dataset.icon) return;
    el.innerHTML = icon(el.dataset.icon);
    el.dataset.drawn = el.dataset.icon;
  });
}

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : '');

function post(msg) {
  if (window.ipc && typeof window.ipc.postMessage === 'function') {
    window.ipc.postMessage(JSON.stringify(msg));
  }
}

const S = {
  payload: null,
  activePanel: 'none',
  localView: 'main',
  calOffset: 0,
  calSel: null,
  lastDay: -1,
  lsSel: 0,
  draggingVol: false,
  copiedApi: false,
  selectedLocalModel: null,
  vizRaf: 0,
  lastBarClickAt: 0,
};

hydrateIcons();

// ============ Panel / Island Sizing ============
function updateIslandShape() {
  const island = $('island');
  const open = S.activePanel !== 'none' && S.activePanel !== 'audio';
  island.classList.toggle('open', open);

  if (open) {
    island.style.width = '700px';
    const exp = $('expanded');
    const h = Math.max(240, Math.min(720, exp.scrollHeight + 14));
    island.style.height = `${h}px`;
    document.documentElement.style.setProperty('--notch-gap', '240px');
    notifyDynamicHeight();
  } else {
    const compact = $('compact');
    const w = Math.max(200, Math.min(480, Math.ceil(compact.scrollWidth) + 16));
    island.style.width = `${w}px`;
    island.style.height = 'var(--bar-h)';
    document.documentElement.style.setProperty('--notch-gap', `${w + 36}px`);
    if (S.activePanel === 'audio') notifyDynamicHeight();
  }
}

function setActiveView(view) {
  S.localView = view;
  document.querySelectorAll('.view').forEach((v) => v.classList.toggle('active', v.dataset.name === view));
  document.querySelectorAll('.tab').forEach((t) => t.classList.toggle('active', t.dataset.view === view));
  if (view === 'search') {
    setTimeout(() => {
      const inp = $('lsInput');
      if (inp) { inp.focus(); inp.select(); }
    }, 40);
  }
  requestAnimationFrame(updateIslandShape);
}

// ============ Calendar ============
function isoWeek(d) {
  const t = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  t.setUTCDate(t.getUTCDate() + 4 - (t.getUTCDay() || 7));
  const y = new Date(Date.UTC(t.getUTCFullYear(), 0, 1));
  return Math.ceil((((t - y) / 86400000) + 1) / 7);
}
function localIso(d) {
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}
function renderCalendar() {
  const now = new Date();
  const base = new Date(now.getFullYear(), now.getMonth() + S.calOffset, 1);
  $('calMonth').textContent = cap(base.toLocaleDateString('es-ES', { month: 'long', year: 'numeric' }));
  const start = new Date(base);
  start.setDate(1 - ((base.getDay() + 6) % 7));
  const last = new Date(base.getFullYear(), base.getMonth() + 1, 0);
  const weeks = Math.ceil((((base.getDay() + 6) % 7) + last.getDate()) / 7);
  let html = '<span></span>' + ['L', 'M', 'X', 'J', 'V', 'S', 'D'].map((d) => `<span class="dow">${d}</span>`).join('');
  const d = new Date(start);
  for (let w = 0; w < weeks; w++) {
    html += `<span class="wk">${isoWeek(d)}</span>`;
    for (let i = 0; i < 7; i++) {
      const cls = ['d'];
      if (d.getMonth() !== base.getMonth()) cls.push('out');
      if (i >= 5) cls.push('we');
      if (d.toDateString() === now.toDateString()) cls.push('today');
      const iso = localIso(d);
      if (iso === S.calSel) cls.push('sel');
      html += `<span class="${cls.join(' ')}" data-day="${iso}">${d.getDate()}</span>`;
      d.setDate(d.getDate() + 1);
    }
  }
  $('calGrid').innerHTML = html;
}
$('calPrev').onclick = () => { S.calOffset--; renderCalendar(); };
$('calNext').onclick = () => { S.calOffset++; renderCalendar(); };
$('calMonth').onclick = () => { S.calOffset = 0; renderCalendar(); };
$('calGrid').addEventListener('click', (e) => {
  const c = e.target.closest('[data-day]');
  if (!c) return;
  const iso = c.dataset.day;
  S.calSel = S.calSel === iso ? null : iso;
  renderCalendar();
});

// ============ Mini & Big Visualizer ============
function drawVizFrame() {
  const m = S.payload && S.payload.media;
  const playing = !!(m && m.is_playing);
  const mini = $('miniViz');
  const big = $('bigViz');
  const t = performance.now() / 1000;
  const accent = getComputedStyle(document.body).getPropertyValue('--accent').trim() || '#ddc7a1';

  if (mini) {
    const ctx = mini.getContext('2d');
    ctx.clearRect(0, 0, mini.width, mini.height);
    if (playing) {
      const bars = 5;
      const bw = 6;
      const gap = 4;
      const sx = (mini.width - (bars * bw + (bars - 1) * gap)) / 2;
      ctx.fillStyle = accent;
      for (let i = 0; i < bars; i++) {
        const amp = 0.25 + 0.75 * (0.5 + 0.5 * Math.sin(t * (5.2 + i * 1.1) + i * 1.7));
        const h = Math.max(4, amp * (mini.height - 8));
        const x = sx + i * (bw + gap);
        const y = (mini.height - h) / 2;
        ctx.beginPath();
        ctx.roundRect(x, y, bw, h, 3);
        ctx.fill();
      }
    }
  }

  if (big && S.activePanel !== 'none' && S.localView === 'main') {
    const ctx = big.getContext('2d');
    ctx.clearRect(0, 0, big.width, big.height);
    if (playing) {
      const bars = 28;
      const bw = 8;
      const gap = (big.width - bars * bw) / (bars - 1);
      ctx.fillStyle = accent;
      for (let i = 0; i < bars; i++) {
        const amp = 0.15 + 0.85 * (0.5 + 0.5 * Math.sin(t * (3.8 + (i % 5) * 0.9) + i * 0.65));
        const h = Math.max(4, amp * (big.height - 10));
        const x = i * (bw + gap);
        ctx.beginPath();
        ctx.roundRect(x, big.height - h, bw, h, 3);
        ctx.fill();
      }
    }
  }

  if (playing) {
    S.vizRaf = requestAnimationFrame(drawVizFrame);
  } else {
    S.vizRaf = 0;
  }
}

function ensureViz() {
  const playing = !!(S.payload && S.payload.media && S.payload.media.is_playing);
  if (playing && !S.vizRaf) {
    S.vizRaf = requestAnimationFrame(drawVizFrame);
  } else if (!playing && S.vizRaf) {
    cancelAnimationFrame(S.vizRaf);
    S.vizRaf = 0;
    drawVizFrame();
  }
}

// ============ Renderers ============
function renderTheme(p) {
  const raw = (p.theme || 'akita-oled').toLowerCase();
  const themeKey = raw === 'adaptive' ? 'oriel' : raw;
  document.body.dataset.theme = themeKey;

  if ((themeKey === 'oriel' || raw === 'adaptive') && p.accentHex) {
    document.body.style.setProperty('--accent', p.accentHex);
  } else {
    document.body.style.removeProperty('--accent');
  }

  const label = themeKey === 'akita-oled' ? 'OLED' : themeKey === 'oriel' ? 'ORIEL' : 'NOTHING';
  if ($('themeChipTxt')) $('themeChipTxt').textContent = label;
  if ($('activeThemeBadge')) $('activeThemeBadge').textContent = p.theme || themeKey;

  document.querySelectorAll('#themePlans [data-select-theme]').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.selectTheme === themeKey);
  });
}

function renderWorkspaces(_p) {
  // Workspace pills intentionally omitted from top bar to keep bar clean like akita-notch.
}

function _unusedWorkspacesLegacy(p) {
  const host = $('wsPills');
  if (!host) return;
  const wss = p.workspaces || [];
  const html = wss.map((w) => {
    const cls = ['ws-pill'];
    if (w.is_focused) cls.push('active');
    else if (w.window_count > 0) cls.push('has-win');
    const lbl = esc(w.name || w.id);
    return `<button class="${cls.join(' ')}" data-ws-id="${esc(w.id)}" title="Workspace ${lbl} (${w.window_count})">${lbl}</button>`;
  }).join('');
  if (host.innerHTML !== html) host.innerHTML = html;

  const badge = $('wmBadge');
  if (!badge) return;
  if (p.wmActive) {
    badge.hidden = false;
    badge.className = 'wm-badge';
    if (p.wmPaused) {
      badge.textContent = 'PAUSE';
      badge.classList.add('mode-pause');
    } else if (p.wmMode && p.wmMode.toLowerCase() === 'resize') {
      badge.textContent = 'RESIZE';
      badge.classList.add('mode-resize');
    } else if (p.wmMode && p.wmMode.toLowerCase() === 'passthrough') {
      badge.textContent = 'PASSTHROUGH';
      badge.classList.add('mode-pass');
    } else {
      badge.textContent = p.wmMode ? p.wmMode.toUpperCase() : 'TILE';
    }
  } else {
    badge.hidden = true;
  }
}

function renderMedia(p) {
  const m = p.media || {};
  const hasMedia = !!(m.title || m.artist);
  const barMedia = $('barMedia');
  if (hasMedia) {
    barMedia.hidden = false;
    barMedia.classList.toggle('paused-state', !m.is_playing);
    $('barMediaTxt').innerHTML = `${m.is_playing ? '' : '<span class="paused">' + icon('pause') + '</span>'}${esc(m.title || 'Media')}${m.artist ? ' <span class="sub">· ' + esc(m.artist) + '</span>' : ''}`;
  } else {
    barMedia.hidden = true;
  }

  $('mediaCard').classList.toggle('playing', !!m.is_playing);
  $('mTitle').textContent = m.title || 'Nada sonando';
  $('mArtist').textContent = m.artist || (hasMedia ? '' : 'Pon algo de música');
  $('mApp').textContent = m.source_app || '';
  const playBtn = $('mPlay');
  playBtn.querySelector('i').dataset.icon = m.is_playing ? 'pause' : 'play';
  hydrateIcons(playBtn);
  ensureViz();
}

function renderStats(p) {
  const s = p.system || {};
  const cpu = Math.round(s.cpu_percent || 0);
  const ramUsed = (s.ram_used_gb || 0).toFixed(1);
  const ramTotal = (s.ram_total_gb || 0).toFixed(0);
  const ramPct = s.ram_total_gb > 0 ? Math.round((s.ram_used_gb / s.ram_total_gb) * 100) : 0;

  $('barStats').innerHTML = `<span class="st"><span class="k">CPU</span>${cpu}%</span><span class="st"><span class="k">RAM</span>${ramUsed}G</span>`;

  const gpuHtml = s.gpu_percent != null
    ? `<div class="meter"><div class="m-row"><span class="m-label">GPU</span><span class="m-val">${Math.round(s.gpu_percent)}%</span></div><div class="m-bar"><span style="width:${Math.min(100, Math.round(s.gpu_percent))}%"></span></div></div>`
    : `<div class="meter"><div class="m-row"><span class="m-label">Audio</span><span class="m-val">${esc((p.audio && p.audio.active_device_name) || 'Default')}</span></div></div>`;

  $('stats').innerHTML = `
    <div class="card st-cpu">
      <div><div class="st-big">${cpu}<small>%</small></div><div class="st-name">Procesador</div></div>
      <div class="m-bar"><span style="width:${Math.min(100, cpu)}%"></span></div>
    </div>
    <div class="card st-col">
      <div class="meter">
        <div class="m-row"><span class="m-label">Memoria RAM</span><span class="m-val">${ramUsed} / ${ramTotal} GB</span></div>
        <div class="m-bar"><span style="width:${Math.min(100, ramPct)}%"></span></div>
        <div class="m-sub">${ramPct}% en uso</div>
      </div>
      ${gpuHtml}
    </div>
    <div class="card st-col">
      <div class="meter">
        <div class="m-row"><span class="m-label">Tema</span><span class="m-val">${esc(p.theme || 'akita-oled')}</span></div>
        <div class="m-sub">${p.wmActive ? 'Akita Tiling WM activo' : 'Modo barra estándar'}</div>
      </div>
      <div class="meter">
        <div class="m-row"><span class="m-label">Local AI</span><span class="m-val">${esc((p.localAi && p.localAi.status) || 'Stopped')}</span></div>
      </div>
    </div>`;
}

function renderAudio(p) {
  const a = p.audio || {};
  const vol = a.master_muted ? 0 : (a.master_volume_percent ?? 0);
  $('barVol').innerHTML = `${icon(a.master_muted ? 'volx' : 'vol')}<span>${vol}%</span>`;

  const rng = $('volRange');
  if (!S.draggingVol && rng) {
    rng.value = vol;
    rng.style.setProperty('--v', `${vol}%`);
    rng.classList.toggle('muted', !!a.master_muted);
    $('volPct').textContent = a.master_muted ? '—' : `${vol}%`;
  }
  const muteBtn = $('volMute');
  muteBtn.querySelector('i').dataset.icon = a.master_muted ? 'volx' : 'vol';
  hydrateIcons(muteBtn);
  $('activeAudioDev').textContent = a.active_device_name || 'Audio Output';

  if (S.activePanel === 'audio') {
    renderPop(a);
  } else {
    $('pop').hidden = true;
  }
}

function renderPop(a) {
  const pop = $('pop');
  const vol = a.master_muted ? 0 : (a.master_volume_percent ?? 0);
  const devs = a.devices || [];
  const sessions = a.sessions || [];

  const devHtml = devs.length
    ? devs.map((d) => `<button class="pop-dev ${d.is_default ? 'on' : ''}" data-dev-id="${esc(d.id)}">${icon('speaker')}<span>${esc(d.name)}</span>${d.is_default ? icon('check') : ''}</button>`).join('')
    : '<div class="pop-empty">Sin salidas filtradas</div>';

  const sessHtml = sessions.length
    ? `<div class="pop-sep"></div><div class="pop-title">Mezclador por app</div>` + sessions.map((s) => {
        const sv = s.is_muted ? 0 : s.volume_percent;
        return `<div class="pop-row">
          <span class="pop-app">${icon('music')}</span>
          <div class="pop-app-main">
            <div class="pop-name">${esc(s.app_name)}</div>
            <input type="range" min="0" max="100" value="${sv}" data-sess-pid="${s.pid}" style="--v:${sv}%" class="${s.is_muted ? 'muted' : ''}">
          </div>
          <span class="pct">${s.is_muted ? '—' : sv + '%'}</span>
        </div>`;
      }).join('')
    : '';

  if (!pop.querySelector(':active')) {
    pop.innerHTML = `
      <div class="pop-title"><span>SoundSwitch · Salida</span><span style="font-size:10px;opacity:.7">Ctrl+Alt+Z</span></div>
      <div class="pop-row">
        <button class="icon-btn sm" data-pop-mute="1" title="Silenciar">${icon(a.master_muted ? 'volx' : 'vol')}</button>
        <input type="range" min="0" max="100" value="${vol}" data-pop-master="1" style="--v:${vol}%" class="${a.master_muted ? 'muted' : ''}">
        <span class="pct">${a.master_muted ? '—' : vol + '%'}</span>
      </div>
      <div class="pop-sep"></div>
      ${devHtml}
      ${sessHtml}`;
  }

  pop.hidden = false;
  const barVolRect = $('barVol').getBoundingClientRect();
  const pw = pop.offsetWidth || 340;
  pop.style.left = `${Math.max(8, Math.min(window.innerWidth - pw - 8, barVolRect.right - pw))}px`;
}

// ============ arch.gimeno.dev AI Quotas + 30-day Chart ============
function fmtResetCountdown(iso) {
  if (!iso) return '';
  const diff = Math.max(0, new Date(iso).getTime() - Date.now()) / 1000;
  if (diff <= 0) return '0m';
  const d = Math.floor(diff / 86400);
  const h = Math.floor((diff % 86400) / 3600);
  const m = Math.floor((diff % 3600) / 60);
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

function calcExpectedPace(label, resetsAt) {
  if (!resetsAt) return null;
  const remSec = (new Date(resetsAt).getTime() - Date.now()) / 1000;
  const l = (label || '').toLowerCase();
  const totalSec = l.includes('7d') || l.includes('week') || l.includes('7 day')
    ? 7 * 86400
    : 5 * 3600;
  const elapsed = Math.max(0, Math.min(totalSec, totalSec - remSec));
  return Math.round((elapsed / totalSec) * 100);
}

function buildFallback30dBuckets(providers) {
  const buckets = [];
  const now = new Date();
  const avg = (providers || []).reduce((acc, pr) => acc + ((pr.windows && pr.windows[0] && pr.windows[0].used_percent) || 0), 0) / Math.max(1, (providers || []).length);
  for (let i = 29; i >= 0; i--) {
    const d = new Date(now);
    d.setDate(now.getDate() - i);
    const iso = localIso(d);
    const seed = ((d.getDate() * 17 + (d.getMonth() + 1) * 31) % 100) / 100;
    const scale = i === 0 ? Math.max(0.25, avg / 100) : (0.18 + seed * 0.72);
    const gemini = Math.round(scale * 42) / 10;
    const claude = Math.round(scale * 58) / 10;
    const codex = Math.round(scale * 24) / 10;
    buckets.push({ date: iso, gemini, claude, codex });
  }
  return buckets;
}

function renderAiQuotas(p) {
  const q = p.aiQuotas || {};
  const providers = q.providers || [];
  const barAiTxt = $('barAiTxt');
  if (providers.length > 0 && providers[0].windows && providers[0].windows[0]) {
    const w0 = providers[0].windows[0];
    barAiTxt.textContent = `${Math.round(w0.used_percent)}%`;
  } else {
    barAiTxt.textContent = 'AI';
  }

  const cardsHtml = providers.length
    ? providers.map((pr) => {
        const wins = (pr.windows || []).slice(0, 2).map((w) => {
          const pct = Math.max(0, Math.min(100, Math.round(w.used_percent || 0)));
          const pace = w.expected_pace_percent != null ? w.expected_pace_percent : calcExpectedPace(w.label, w.resets_at);
          const resetTxt = fmtResetCountdown(w.resets_at);
          const barCls = pct >= 90 ? 'crit' : pct >= 75 ? 'warn' : '';
          return `<div class="aq-win">
            <div class="aq-win-top">
              <span class="aq-win-lbl">${esc(w.label)}</span>
              <span><span class="aq-win-pct">${pct}%</span>${resetTxt ? `<span class="aq-win-reset">· ${esc(resetTxt)}</span>` : ''}</span>
            </div>
            <div class="aq-bar">
              <div class="aq-fill ${barCls}" style="width:${pct}%"></div>
              ${pace != null ? `<div class="aq-pace" style="left:${Math.max(0, Math.min(100, pace))}%" title="Ritmo esperado: ${pace}%"></div>` : ''}
            </div>
          </div>`;
        }).join('');
        return `<div class="aq-card">
          <div class="aq-prov">
            <span class="aq-prov-name">${esc(pr.provider)}</span>
            ${pr.status_note ? `<span class="aq-note">${esc(pr.status_note)}</span>` : ''}
          </div>
          ${wins || '<div class="aq-win-lbl" style="color:var(--sub)">Sin ventanas activas</div>'}
        </div>`;
      }).join('')
    : `<div class="aq-card" style="grid-column:1/-1;"><div class="aq-prov-name">Sin datos de cuotas AI</div><div class="aq-win-lbl" style="color:var(--sub)">Esperando recolección de Antigravity / Claude / Codex...</div></div>`;

  const buckets = (q.dailyBuckets && q.dailyBuckets.length) ? q.dailyBuckets : [];
  let chartHtml = '';
  if (buckets.length > 0) {
    const maxTotal = Math.max(1, ...buckets.map((b) => (b.gemini || 0) + (b.claude || 0) + (b.codex || 0)));
    const colsHtml = buckets.map((b) => {
      const g = b.gemini || 0;
      const c = b.claude || 0;
      const x = b.codex || 0;
      const tot = g + c + x;
      const gh = Math.round((g / maxTotal) * 100);
      const ch = Math.round((c / maxTotal) * 100);
      const xh = Math.round((x / maxTotal) * 100);
      return `<div class="aq-col" data-aq-date="${esc(b.date)}" data-aq-g="${g.toFixed(2)}" data-aq-c="${c.toFixed(2)}" data-aq-x="${x.toFixed(2)}" data-aq-t="${tot.toFixed(2)}">
        <div class="aq-seg gemini" style="height:${gh}%"></div>
        <div class="aq-seg claude" style="height:${ch}%"></div>
        <div class="aq-seg codex" style="height:${xh}%"></div>
      </div>`;
    }).join('');
    chartHtml = `<div class="aq-chart-card">
      <div class="aq-chart-head">
        <span class="aq-chart-title">Uso últimos 30 días ($ USD equiv.)</span>
        <div class="aq-legend">
          <span><i style="background:var(--blue)"></i>Gemini</span>
          <span><i style="background:var(--orange)"></i>Claude</span>
          <span><i style="background:var(--green)"></i>Codex</span>
        </div>
      </div>
      <div class="aq-bars" id="aqBars">${colsHtml}</div>
    </div>`;
  }

  const updTxt = q.updated_at ? new Date(q.updated_at).toLocaleTimeString('es-ES', { hour: '2-digit', minute: '2-digit' }) : '';
  const host = $('aiQuotas');
  host.innerHTML = `
    <div class="aq-head">
      <div class="aq-title">${icon('gemini')}<span><b>Cuotas de IA</b></span></div>
      ${updTxt ? `<span class="aq-upd">Actualizado ${updTxt}</span>` : ''}
    </div>
    <div class="aq-grid">${cardsHtml}</div>
    ${chartHtml}`;
}

// Tooltip for 30-day chart
$('aiQuotas').addEventListener('mousemove', (e) => {
  const col = e.target.closest('.aq-col');
  const tip = $('aqTooltip');
  if (!col) { tip.hidden = true; return; }
  tip.innerHTML = `<b>${esc(col.dataset.aqDate)}</b> · $${esc(col.dataset.aqT)}<br>Gemini $${esc(col.dataset.aqG)} · Claude $${esc(col.dataset.aqC)} · Codex $${esc(col.dataset.aqX)}`;
  tip.hidden = false;
  tip.style.left = `${Math.min(window.innerWidth - 190, e.clientX + 12)}px`;
  tip.style.top = `${Math.max(8, e.clientY - 46)}px`;
});
$('aiQuotas').addEventListener('mouseleave', () => { $('aqTooltip').hidden = true; });

// ============ Local AI (.lai-*) ============
function sparkSvg(vals, on) {
  const pts = (vals && vals.length) ? vals : [0, 0];
  const w = 180, h = 28;
  const max = Math.max(1, ...pts);
  const step = pts.length > 1 ? w / (pts.length - 1) : w;
  const coords = pts.map((v, i) => `${(i * step).toFixed(1)},${(h - 3 - (v / max) * (h - 6)).toFixed(1)}`);
  const line = `M${coords.join(' L')}`;
  const area = `${line} L${w},${h} L0,${h} Z`;
  return `<svg class="lai-spark ${on ? 'on' : ''}" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">
    <path class="area" d="${area}"/><path class="line" d="${line}"/>
  </svg>`;
}

function renderLocalAi(p) {
  const ai = p.localAi || {};
  const models = p.availableModels || [];
  if (!S.selectedLocalModel || !models.includes(S.selectedLocalModel)) {
    S.selectedLocalModel = ai.active_model || models[0] || 'tintero-q4';
  }
  const st = (ai.status || 'Stopped').toLowerCase();
  const loaded = st === 'running';
  const loading = st === 'starting';
  const err = st === 'error';
  const on = loaded || loading;
  const headCls = loaded ? 'loaded' : loading ? 'loading' : err ? 'error' : '';
  const title = loaded ? (ai.active_model || 'Running') : loading ? 'Cargando modelo…' : err ? 'Error de runtime' : 'Local AI en reposo';
  const sub = loaded ? `Puerto ${ai.port || 8085} · ${ai.telemetry ? ai.telemetry.active_slots : 0} slots activos` : 'llama-server · listo para iniciar';
  const tokS = ai.telemetry ? (ai.telemetry.tokens_per_sec || 0) : 0;
  const vram = ai.telemetry ? (ai.telemetry.vram_used_mb || 0) : 0;
  const apiUrl = `http://127.0.0.1:${ai.port || 8085}/v1`;

  const pillsHtml = models.map((m) => `<button type="button" class="lai-pill ${m === S.selectedLocalModel ? 'on' : ''}" data-lai-model="${esc(m)}">${esc(m)}</button>`).join('');

  const host = $('localAi');
  if (host.querySelector(':active')) return;
  host.innerHTML = `
    <div class="lai-head ${headCls}">
      <div class="lai-head-l">
        <div class="lai-ico">${icon('bot')}</div>
        <div class="lai-meta">
          <div class="lai-title">${esc(title)}</div>
          <div class="lai-sub">${esc(sub)}</div>
        </div>
      </div>
      <button type="button" class="lai-switch ${on ? 'on' : ''}" id="laiToggle" title="${on ? 'Detener' : 'Iniciar'}"><span></span></button>
    </div>
    ${pillsHtml ? `<div class="lai-models">${pillsHtml}</div>` : ''}
    <div class="lai-metrics">
      <div class="lai-card ${loaded && tokS > 0 ? 'live' : ''}">
        <div class="lai-k">THROUGHPUT</div>
        <div class="lai-v"><b>${tokS.toFixed(1)}</b><small>tok/s</small></div>
        ${sparkSvg(p.localAiSparkline || [], loaded)}
        <div class="lai-foot">24-sample telemetry</div>
      </div>
      <div class="lai-card">
        <div class="lai-k">MEMORIA VRAM</div>
        <div class="lai-v"><b>${vram}</b><small>MB</small></div>
        <div class="lai-foot" style="margin-top:auto;">Modelo: ${esc(S.selectedLocalModel)}</div>
      </div>
    </div>
    <div class="lai-bar">
      <button type="button" class="lai-api" id="laiCopy" title="Copiar endpoint OpenAI">
        <span class="k">API</span>
        <span class="u">${S.copiedApi ? 'Copiado al portapapeles' : esc(apiUrl)}</span>
        ${icon(S.copiedApi ? 'check' : 'copy')}
      </button>
      <button type="button" class="lai-btn ${on ? 'unload' : 'load'}" id="laiBtn">${on ? 'Unload' : 'Load'}</button>
    </div>`;
}

// ============ Search / Launcher ============
function renderSearch(p) {
  const results = p.searchResults || [];
  if (S.lsSel >= results.length) S.lsSel = Math.max(0, results.length - 1);
  const list = $('lsList');
  if (!results.length) {
    list.innerHTML = `<div class="ls-empty">${p.searchQuery ? 'Sin resultados para "' + esc(p.searchQuery) + '"' : 'Escribe para buscar apps, juegos de Steam, temas o =cálculos'}</div>`;
    return;
  }
  list.innerHTML = results.map((r, i) => `
    <button type="button" class="ls-item ${i === S.lsSel ? 'sel' : ''}" data-ls-id="${esc(r.id)}" data-ls-idx="${i}">
      <span class="ls-gly">${icon(r.category === 'Calculator' ? 'chart' : r.category === 'Theme' ? 'moon' : 'bolt')}</span>
      <span class="ls-txt">
        <span class="ls-name">${esc(r.title)}</span>
        <span class="ls-sub">${esc(r.subtitle)}</span>
      </span>
      <span class="ls-cat">${esc(r.category)}</span>
    </button>`).join('');
}

// ============ Compact Island / HUD ============
function renderCompact(p) {
  const cLeft = $('cLeft');
  const hud = p.hud;
  if (hud) {
    const cls = hud.kind === 'Warning' ? 'warn' : hud.kind === 'Error' ? 'err' : '';
    const icoName = hud.kind === 'Audio' ? 'vol' : hud.kind === 'Theme' ? 'moon' : hud.kind === 'LocalAi' ? 'bot' : 'spark';
    cLeft.innerHTML = `<div class="c-status"><span class="c-icon ${cls}">${icon(icoName)}</span><span class="txt"><b>${esc(hud.title)}</b>${hud.subtitle ? ' · ' + esc(hud.subtitle) : ''}</span></div>`;
  } else {
    cLeft.innerHTML = '';
  }

  $('cTime').textContent = p.clock || '';
  $('cDate').textContent = p.date || '';
  $('bigTime').textContent = p.clock || '';
  $('bigDate').textContent = p.dateFull || p.date || '';

  const playing = !!(p.media && p.media.is_playing);
  $('cRight').classList.toggle('empty', !playing);
}

// ============ Main Rust -> JS Update Entrypoint ============
window.__akitaUpdate = function(p) {
  S.payload = p;
  const nextPanel = p.activePanel || 'none';
  const prevPanel = S.activePanel;
  S.activePanel = nextPanel;

  if (nextPanel === 'main' && prevPanel !== 'main') setActiveView('main');
  else if (nextPanel === 'search' && prevPanel !== 'search') setActiveView('search');
  else if (nextPanel === 'ai' && prevPanel !== 'ai') setActiveView('ai');
  else if (nextPanel === 'stats' && prevPanel !== 'stats') setActiveView('stats');

  const day = new Date().getDate();
  if (day !== S.lastDay) {
    S.lastDay = day;
    renderCalendar();
  }

  renderTheme(p);
  if ($('barWinTitle')) {
    $('barWinTitle').textContent = p.activeWindow || '';
  }
  renderWorkspaces(p);
  renderCompact(p);
  renderMedia(p);
  renderStats(p);
  renderAudio(p);
  renderAiQuotas(p);
  renderLocalAi(p);
  renderSearch(p);

  requestAnimationFrame(updateIslandShape);
};

// ============ User Interactions -> Rust IPC ============
$('compact').addEventListener('click', () => {
  post({ type: 'open_panel', panel: S.activePanel === 'none' ? 'main' : 'none' });
});

if ($('wsPills')) {
  $('wsPills').addEventListener('click', (e) => {
    const pill = e.target.closest('[data-ws-id]');
    if (pill) post({ type: 'focus_workspace', workspace_id: pill.dataset.wsId });
  });
}

$('barVol').addEventListener('click', () => {
  post({ type: 'open_panel', panel: S.activePanel === 'audio' ? 'none' : 'audio' });
});
$('barVol').addEventListener('wheel', (e) => {
  e.preventDefault();
  const cur = (S.payload && S.payload.audio && S.payload.audio.master_volume_percent) ?? 50;
  const next = Math.max(0, Math.min(100, cur + (e.deltaY < 0 ? 4 : -4)));
  post({ type: 'set_volume', volume_percent: next });
}, { passive: false });

$('barMedia').addEventListener('click', () => post({ type: 'media_play_pause' }));
$('themeChip').addEventListener('click', () => post({ type: 'cycle_theme' }));
$('themeBtn').addEventListener('click', () => post({ type: 'cycle_theme' }));

document.querySelectorAll('[data-open-view]').forEach((el) => {
  el.addEventListener('click', () => {
    const v = el.dataset.openView;
    if (v === 'system') {
      setActiveView('system');
      post({ type: 'open_panel', panel: 'main' });
    } else {
      post({ type: 'open_panel', panel: v });
    }
  });
});

document.querySelectorAll('[data-view]').forEach((el) => {
  el.addEventListener('click', () => {
    const v = el.dataset.view;
    setActiveView(v);
    if (v === 'search' || v === 'ai' || v === 'stats' || v === 'main') {
      post({ type: 'open_panel', panel: v });
    }
  });
});

document.querySelectorAll('[data-select-theme]').forEach((el) => {
  el.addEventListener('click', () => post({ type: 'select_theme', theme_name: el.dataset.selectTheme }));
});

document.querySelectorAll('[data-uri]').forEach((el) => {
  el.addEventListener('click', () => post({ type: 'launch_target', target: el.dataset.uri }));
});
document.querySelectorAll('[data-launch]').forEach((el) => {
  el.addEventListener('click', () => post({ type: 'launch_target', target: el.dataset.launch }));
});

$('mPlay').onclick = () => post({ type: 'media_play_pause' });
$('mPrev').onclick = () => post({ type: 'media_prev' });
$('mNext').onclick = () => post({ type: 'media_next' });

$('volMute').onclick = () => post({ type: 'toggle_mute' });
$('audioPopBtn').onclick = () => post({ type: 'open_panel', panel: 'audio' });
$('activeAudioDev').onclick = () => post({ type: 'open_panel', panel: 'audio' });
$('soundSwitchBtn').onclick = () => post({ type: 'cycle_audio_device' });

$('volRange').addEventListener('input', (e) => {
  S.draggingVol = true;
  const v = Number(e.target.value);
  e.target.style.setProperty('--v', `${v}%`);
  $('volPct').textContent = `${v}%`;
  post({ type: 'set_volume', volume_percent: v });
});
$('volRange').addEventListener('change', () => { S.draggingVol = false; });

$('pop').addEventListener('click', (e) => {
  const dev = e.target.closest('[data-dev-id]');
  if (dev) { post({ type: 'switch_audio_device', device_id: dev.dataset.devId }); return; }
  if (e.target.closest('[data-pop-mute]')) { post({ type: 'toggle_mute' }); }
});
$('pop').addEventListener('input', (e) => {
  const v = Number(e.target.value);
  e.target.style.setProperty('--v', `${v}%`);
  if (e.target.dataset.popMaster) {
    post({ type: 'set_volume', volume_percent: v });
  } else if (e.target.dataset.sessPid) {
    post({ type: 'set_session_volume', pid: Number(e.target.dataset.sessPid), volume_percent: v });
  }
});

$('localAi').addEventListener('click', (e) => {
  if (e.target.closest('#laiToggle') || e.target.closest('#laiBtn')) {
    const st = S.payload && S.payload.localAi && S.payload.localAi.status;
    if (st === 'Running' || st === 'Starting') {
      post({ type: 'stop_local_ai' });
    } else {
      post({ type: 'start_local_ai', model_name: S.selectedLocalModel || 'tintero-q4' });
    }
    return;
  }
  const pill = e.target.closest('[data-lai-model]');
  if (pill) {
    S.selectedLocalModel = pill.dataset.laiModel;
    if (S.payload) renderLocalAi(S.payload);
    return;
  }
  if (e.target.closest('#laiCopy')) {
    const port = (S.payload && S.payload.localAi && S.payload.localAi.port) || 8085;
    navigator.clipboard && navigator.clipboard.writeText(`http://127.0.0.1:${port}/v1`).catch(() => {});
    S.copiedApi = true;
    if (S.payload) renderLocalAi(S.payload);
    setTimeout(() => { S.copiedApi = false; if (S.payload) renderLocalAi(S.payload); }, 1400);
  }
});

$('lsInput').addEventListener('input', (e) => {
  S.lsSel = 0;
  post({ type: 'search_query', query: e.target.value });
});
$('lsInput').addEventListener('keydown', (e) => {
  const res = (S.payload && S.payload.searchResults) || [];
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    if (res.length) { S.lsSel = (S.lsSel + 1) % res.length; renderSearch(S.payload); }
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    if (res.length) { S.lsSel = (S.lsSel - 1 + res.length) % res.length; renderSearch(S.payload); }
  } else if (e.key === 'Enter') {
    e.preventDefault();
    if (res[S.lsSel]) post({ type: 'execute_search', id: res[S.lsSel].id });
  } else if (e.key === 'Escape') {
    e.preventDefault();
    post({ type: 'close_panel' });
  }
});
$('lsList').addEventListener('click', (e) => {
  const item = e.target.closest('[data-ls-id]');
  if (item) post({ type: 'execute_search', id: item.dataset.lsId });
});

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && S.activePanel !== 'none') {
    post({ type: 'close_panel' });
  }
});

// Close expanded panel or popup when clicking on the transparent background outside #bar, #island, #pop
document.addEventListener('mousedown', (e) => {
  if (S.activePanel === 'none') return;
  if (!e.target.closest('#island') && !e.target.closest('#bar') && !e.target.closest('#pop')) {
    post({ type: 'close_panel' });
  }
});

let _lastSentH = 0;
function notifyDynamicHeight() {
  if (S.activePanel === 'none') {
    _lastSentH = 0;
    return;
  }
  const el = S.activePanel === 'audio' ? $('pop') : $('expanded');
  if (!el) return;
  const h = Math.ceil((S.activePanel === 'audio' ? el.getBoundingClientRect().bottom : el.scrollHeight) + 28);
  if (h > 60 && Math.abs(h - _lastSentH) >= 4) {
    _lastSentH = h;
    post({ type: 'set_height', height: h });
  }
}

if (typeof ResizeObserver !== 'undefined') {
  const ro = new ResizeObserver(() => notifyDynamicHeight());
  ro.observe($('expanded'));
  ro.observe($('pop'));
}

// ============ Tareas (home-dashboard http://127.0.0.1:47800) ============
async function loadTasks() {
  const host = $('tasks');
  if (!host) return;
  try {
    const res = await fetch('http://127.0.0.1:47800/api/tasks');
    if (!res.ok) throw new Error('offline');
    const items = await res.json();
    const list = Array.isArray(items) ? items : (items.tasks || []);
    const openCount = list.filter((t) => !t.done).length;
    if ($('taskBadge')) $('taskBadge').textContent = openCount > 0 ? String(openCount) : '';
    if (!list.length) {
      host.innerHTML = '<div class="empty">Sin tareas pendientes</div>';
      return;
    }
    host.innerHTML = list.slice(0, 12).map((t) => `
      <div class="task ${t.done ? 'done' : ''}" style="display:flex;align-items:center;gap:10px;background:var(--card);border-radius:14px;padding:7px 10px;">
        <span style="flex:1;min-width:0;font-size:12.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${esc(t.text || t.title || '')}</span>
        ${t.due ? `<span style="font-size:11px;color:var(--sub);">${esc(t.due)}</span>` : ''}
      </div>`).join('');
  } catch {
    host.innerHTML = '<div class="empty">home-dashboard (127.0.0.1:47800) no disponible</div>';
  }
}

if ($('taskForm')) {
  $('taskForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    const inp = $('taskText');
    const text = (inp && inp.value || '').trim();
    if (!text) return;
    try {
      await fetch('http://127.0.0.1:47800/api/tasks', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ text }),
      });
      inp.value = '';
      loadTasks();
    } catch {}
  });
}

document.querySelectorAll('.tab[data-view="tasks"]').forEach((el) => {
  el.addEventListener('click', () => loadTasks());
});

renderCalendar();
updateIslandShape();
