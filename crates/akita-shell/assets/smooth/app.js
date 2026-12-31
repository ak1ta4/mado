// Mado Smooth V2 (v8) — Pure OLED × Gruvbox Multi-Tab Shell Controller
(() => {
  const OPENCODE_LOGO_PNG = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAGAAAAB4CAYAAAANHffOAAAACXBIWXMAAAAAAAAAAQCEeRdzAAACTUlEQVR4nO3dzY4BYRCFYSZhRWixlrgW8RcsRLB15Sza1u8NfOOISWY3Y9FTU11vJWd/qp+yaqFyPp8TsUvFukD0AABA7AAAQOwAAEDsAABA7AAAQOwAAEDsAABA7AAAQOwAAEDsAFB2gNPp5DruAe73u+u4BtAFHQ6H636/v3iMuhf9KSgEQKV1PVqg1+v1G41GM8uyTrvdzjxEXdVZ3bWDdikKolAAXZEWqTgdddcOrgF0TVrm4zFVJ6Ou6qzu7gH0kdYyWszymt+Zr67qDoDBAGA8ABgPAMYDgPEAYDwAGA8AxgOA8QBgPAAYDwDGA4DxAGA8ABgPAMYDgPGUDaDzWkqv+aoe8uoqAP+vJFutltuX8uruGkBf6eh2u/3HRTXr9XqnVqtlHqKu6qzubr+WcrvdUp7nablcXgeDwWU8Hl9Go5GLqKs6q7t20C5uAbbbbZpOp2mxWKT5fO4i6qrO6u4eYL1ep8lkkmazmauos7q7B9hsNs9ldFnWD/W3UVd1VncAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAwP7hAuAgpQPQ7y5Y//7Du1HnUgCsVqs0HA6fC+mqPERd1VndXQMcj8e02+2ei+iaPEWd1V07uAP4DqEFdEUeo+5FPfg/AVB0PZ5T9PPhzzx/iHsAAsC/DgAAxA4AAMQOAADEDgAAxA4AAMQOAADEDgAAxA4AAMQOAADEDgDG+QTZgykBYANjmQAAAABJRU5ErkJggg==';
  const CODEX_LOGO_PNG = 'data:image/png;base64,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';
  const $ = (id) => document.getElementById(id);
  const send = (ch, payload = {}) => {
    try {
      window.ipc && window.ipc.postMessage(JSON.stringify({ ch, payload }));
    } catch (_) {}
  };

  let state = null;
  let audioDetail = null;
  let procsList = [];
  let activeSurface = ''; // '', 'hub:resumen', 'hub:ai', 'hub:localai', 'hub:system', 'hub:audio', 'hub:network', 'search', 'tray', 'power', 'ctx'
  let ctxApp = null;
  let calDate = new Date();
  let selectedDayKey = ''; // 'YYYY-MM-DD' when user clicks a day on the calendar
  let editingTodoId = '';
  let todosLarge = false;
  let calLarge = false;
  const firedReminders = new Set();
  let searchSeq = 0;
  let searchItems = [];
  let searchIdx = 0;
  let toastTimer = null;
  let draggingMaster = false;
  const draggingSessions = new Set();

  // ==================== SYNCHRONOUS ZERO-LATENCY SHAPE SYNC ====================
  let lastShapeSig = '';
  let roTimer = null;

  let lastCoverThumb = '';
  let mediaLastSyncMs = 0;
  let mediaPosBase = 0;
  let mediaDurBase = 0;
  let mediaIsPlaying = false;

  function untransformedRect(el) {
    // For #hub-drawer (Dynamic Island morph), ALWAYS report full target box so
    // SetWindowRgn locks ONCE without clipping borders or stalling 144Hz morph frames!
    if (el.id === 'hub-drawer') {
      const tw = Number(el.dataset.targetW) || Math.min(780, window.innerWidth - 20);
      const th = Number(el.dataset.targetH) || Math.max(el.offsetHeight, 38);
      const tx = Math.round((window.innerWidth - tw) / 2);
      return { x: Math.floor(tx), y: 10, w: Math.ceil(tw), h: Math.ceil(th), r: 16 };
    }
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    if (w <= 1 || h <= 1) return null;
    let x = el.offsetLeft;
    let y = el.offsetTop;
    if (el.id === 'search-modal' || el.id === 'island-center') {
      x = Math.round((window.innerWidth - w) / 2);
    }
    const rad = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
    return { x: Math.floor(x), y: Math.floor(y), w: Math.ceil(w), h: Math.ceil(h), r: Math.round(rad) };
  }

  function sampleCoverGlow(dataUrl) {
    const center = $('island-center');
    if (!center) return;
    if (!dataUrl) {
      center.style.setProperty('--cover-rgb', '221, 153, 88');
      return;
    }
    const img = new Image();
    img.onload = () => {
      try {
        const cv = document.createElement('canvas');
        cv.width = 16; cv.height = 16;
        const ctx = cv.getContext('2d');
        ctx.drawImage(img, 0, 0, 16, 16);
        const d = ctx.getImageData(0, 0, 16, 16).data;
        let r = 0, g = 0, b = 0, wSum = 0;
        for (let i = 0; i < d.length; i += 4) {
          const cr = d[i], cg = d[i + 1], cb = d[i + 2];
          const maxC = Math.max(cr, cg, cb), minC = Math.min(cr, cg, cb);
          const sat = maxC > 0 ? (maxC - minC) / maxC : 0;
          const lum = (cr * 0.299 + cg * 0.587 + cb * 0.114) / 255;
          if (lum < 0.12 || lum > 0.94) continue;
          const wt = 0.25 + sat * 2.4;
          r += cr * wt; g += cg * wt; b += cb * wt; wSum += wt;
        }
        if (wSum > 0.5) {
          let rr = Math.round(r / wSum);
          let gg = Math.round(g / wSum);
          let bb = Math.round(b / wSum);
          const peak = Math.max(rr, gg, bb, 1);
          const low = Math.min(rr, gg, bb);
          const finalSat = (peak - low) / peak;
          // If album art is grayscale/B&W, keep cohesive Gruvbox amber (#DD9958)
          if (finalSat < 0.18) {
            center.style.setProperty('--cover-rgb', '221, 153, 88');
          } else {
            if (peak < 185) {
              const k = 195 / peak;
              rr = Math.min(255, Math.round(rr * k));
              gg = Math.min(255, Math.round(gg * k));
              bb = Math.min(255, Math.round(bb * k));
            }
            center.style.setProperty('--cover-rgb', `${rr}, ${gg}, ${bb}`);
          }
        } else {
          center.style.setProperty('--cover-rgb', '221, 153, 88');
        }
      } catch (_) {
        center.style.setProperty('--cover-rgb', '221, 153, 88');
      }
    };
    img.src = dataUrl;
  }

  function weatherInfo(code, isDay) {
    const c = Number(code || 0);
    if (c === 0) return {
      desc: isDay ? 'Despejado' : 'Noche despejada',
      svg: isDay
        ? '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>'
        : '<svg viewBox="0 0 24 24"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>',
    };
    if (c <= 3) return {
      desc: c === 1 ? 'Poco nublado' : c === 2 ? 'Parcialmente nublado' : 'Nublado',
      svg: '<svg viewBox="0 0 24 24"><path d="M17.5 19H9a5 5 0 1 1 1.5-9.8A4.5 4.5 0 0 1 19 11a3.5 3.5 0 0 1-1.5 8z"/></svg>',
    };
    if (c === 45 || c === 48) return {
      desc: 'Niebla',
      svg: '<svg viewBox="0 0 24 24"><path d="M4 14h16M6 18h12M3 10h18"/></svg>',
    };
    if (c >= 51 && c <= 67 || c >= 80 && c <= 82) return {
      desc: 'Lluvia',
      svg: '<svg viewBox="0 0 24 24"><path d="M17.5 15H9a4.5 4.5 0 1 1 1.4-8.8A4 4 0 0 1 18.5 8a3 3 0 0 1-1 7z"/><path d="M9 19l-1 2M13 19l-1 2M17 19l-1 2"/></svg>',
    };
    if (c >= 71 && c <= 77) return {
      desc: 'Nieve',
      svg: '<svg viewBox="0 0 24 24"><path d="M12 2v20M2 12h20M4.9 4.9l14.2 14.2M19.1 4.9L4.9 19.1"/></svg>',
    };
    if (c >= 95) return {
      desc: 'Tormenta',
      svg: '<svg viewBox="0 0 24 24"><path d="M17.5 14H9a4.5 4.5 0 1 1 1.4-8.8A4 4 0 0 1 18.5 7.5a3 3 0 0 1-1 6.5z"/><path d="M13 14l-2 4h3l-2 4"/></svg>',
    };
    return {
      desc: 'Variable',
      svg: '<svg viewBox="0 0 24 24"><path d="M17.5 19H9a5 5 0 1 1 1.5-9.8A4.5 4.5 0 0 1 19 11a3.5 3.5 0 0 1-1.5 8z"/></svg>',
    };
  }

  function loadColor(pct) {
    if (pct >= 85) return 'var(--red)';
    if (pct >= 68) return 'var(--orange)';
    if (pct >= 42) return 'var(--gold)';
    return 'var(--green)';
  }

  function updateMediaProgressVisual() {
    const wrap = $('bar-media-prog');
    const fill = $('bar-media-prog-fill');
    if (!wrap || !fill) return;
    if (!state || !state.media || !state.media.title) {
      wrap.classList.add('hidden');
      return;
    }
    wrap.classList.remove('hidden');
    if (mediaDurBase > 1) {
      wrap.classList.remove('live');
      const elapsed = mediaIsPlaying ? (Date.now() - mediaLastSyncMs) / 1000 : 0;
      const cur = Math.min(mediaDurBase, Math.max(0, mediaPosBase + elapsed));
      fill.style.width = `${((cur / mediaDurBase) * 100).toFixed(2)}%`;
    } else if (mediaIsPlaying) {
      wrap.classList.add('live');
    } else {
      wrap.classList.remove('live');
      fill.style.width = '0%';
    }
  }
  setInterval(updateMediaProgressVisual, 350);

  function syncShapeNow(force = false) {
    const rects = [];
    document.querySelectorAll('.shape-box').forEach((el) => {
      if (el.classList.contains('hidden')) return;
      const q = untransformedRect(el);
      if (q) rects.push(q);
    });
    const sig = rects.map((q) => `${q.x},${q.y},${q.w},${q.h},${q.r}`).join('|');
    if (!force && sig === lastShapeSig) return;
    lastShapeSig = sig;
    send('shape', { rects });
  }

  function scheduleShapeSync() {
    syncShapeNow();
    requestAnimationFrame(() => syncShapeNow());
  }

  function positionHubTabPill(tabName, instant = false) {
    const pill = $('hub-tab-pill');
    const btn = document.querySelector(`.hub-tab[data-hub-tab="${tabName}"]`);
    if (!pill || !btn) return;
    if (instant) {
      pill.style.transition = 'none';
    }
    pill.style.width = `${btn.offsetWidth}px`;
    pill.style.transform = `translateX(${btn.offsetLeft}px)`;
    if (instant) {
      void pill.offsetWidth;
      pill.style.transition = '';
    }
  }

  // ==================== SURFACE & HUB MANAGEMENT ====================
  function clearActiveBarButtons() {
    document.querySelectorAll('[data-hub], [data-pop]').forEach((b) => b.classList.remove('active'));
  }

  let closeAnimTimer = null;
  let revealIslandTimer = null;
  let hubShrinkRgnTimer = null;

  function syncHubHeight(immediateRgn = false) {
    const hub = $('hub-drawer');
    const inner = $('hub-inner');
    if (!hub || !inner || hub.classList.contains('hidden') || hub.classList.contains('closing') || hub.classList.contains('collapsed')) return;
    const prevH = Number(hub.dataset.targetH) || 0;
    const nextW = Math.min(780, window.innerWidth - 20);
    const nextH = Math.ceil(inner.offsetHeight) + 4; // +4 for 2px top + 2px bottom border
    if (nextH <= 40) return;
    hub.dataset.targetW = String(nextW);
    hub.style.width = `${nextW}px`;
    hub.style.height = `${nextH}px`;
    clearTimeout(hubShrinkRgnTimer);
    if (immediateRgn || nextH >= prevH) {
      hub.dataset.targetH = String(nextH);
      syncShapeNow(true);
    } else {
      // Wait for smooth CSS height shrink before trimming Win32 region
      hubShrinkRgnTimer = setTimeout(() => {
        hub.dataset.targetH = String(nextH);
        syncShapeNow(true);
      }, 330);
    }
  }

  function hideAllImmediate() {
    clearTimeout(closeAnimTimer);
    clearTimeout(revealIslandTimer);
    clearTimeout(hubShrinkRgnTimer);
    const center = $('island-center');
    if (center) center.classList.remove('morphed');
    ['hub-drawer', 'search-modal', 'pop-tray', 'pop-power', 'app-ctx'].forEach((id) => {
      const el = $(id);
      if (el) {
        el.classList.remove('closing', 'collapsed');
        el.classList.add('hidden');
        if (id === 'hub-drawer') {
          el.style.width = '';
          el.style.height = '';
          el.style.transition = '';
        }
      }
    });
  }

  function closeAll(immediate = false, skipNotify = false) {
    clearActiveBarButtons();
    const wasOpen = activeSurface !== '';
    const wasHub = activeSurface.startsWith('hub:');
    activeSurface = '';
    if (wasOpen && !immediate && !skipNotify) {
      send('popoverChanged', { open: false, which: '' });
    }
    if (immediate || !wasOpen) {
      hideAllImmediate();
      syncShapeNow(true);
      return;
    }
    clearTimeout(closeAnimTimer);
    clearTimeout(revealIslandTimer);
    clearTimeout(hubShrinkRgnTimer);

    if (wasHub) {
      const hub = $('hub-drawer');
      const center = $('island-center');
      const islandW = Math.max(200, Math.round((center && center.offsetWidth) || 340));
      hub.style.setProperty('--morph-w', `${islandW}px`);
      hub.classList.add('closing');
      // Reveal Center Island cleanly right as the retracting hub reaches pill size
      revealIslandTimer = setTimeout(() => {
        if (center) center.classList.remove('morphed');
      }, 175);
      closeAnimTimer = setTimeout(() => {
        hideAllImmediate();
        syncShapeNow(true);
      }, 295);
      return;
    }

    // Smooth fade-out for non-hub popups (search, tray, power, ctx)
    ['search-modal', 'pop-tray', 'pop-power', 'app-ctx'].forEach((id) => {
      const el = $(id);
      if (el && !el.classList.contains('hidden')) el.classList.add('closing');
    });
    closeAnimTimer = setTimeout(() => {
      hideAllImmediate();
      syncShapeNow(true);
    }, 155);
  }

  function openHub(tabName) {
    const targetKey = `hub:${tabName}`;
    if (activeSurface === targetKey) {
      closeAll();
      return;
    }
    clearTimeout(closeAnimTimer);
    clearTimeout(revealIslandTimer);
    clearTimeout(hubShrinkRgnTimer);

    // Hide non-hub popups
    ['search-modal', 'pop-tray', 'pop-power', 'app-ctx'].forEach((id) => {
      const el = $(id);
      if (el) { el.classList.remove('closing'); el.classList.add('hidden'); }
    });
    clearActiveBarButtons();

    const wasHubOpen = activeSurface.startsWith('hub:');
    const hub = $('hub-drawer');
    const inner = $('hub-inner');
    const center = $('island-center');
    const islandW = Math.max(200, Math.round((center && center.offsetWidth) || 340));

    hub.classList.remove('closing');
    hub.dataset.tab = tabName;
    hub.classList.remove('hidden');

    document.querySelectorAll('.hub-tab').forEach((t) => {
      t.classList.toggle('active', t.dataset.hubTab === tabName);
    });
    document.querySelectorAll('.hub-view').forEach((v) => {
      v.classList.toggle('active', v.id === `tab-${tabName}`);
    });
    const barBtn = document.querySelector(`[data-hub="${tabName}"]`);
    if (barBtn) barBtn.classList.add('active');

    activeSurface = targetKey;

    // Render active tab SYNCHRONOUSLY before measuring exact target height
    if (tabName === 'resumen') {
      renderCalendar();
      renderResumen();
      send('requestHome');
    } else if (tabName === 'ai') {
      renderAiQuotas();
      send('requestAi');
    } else if (tabName === 'localai') {
      renderLocalAi();
      send('requestLocalAi');
    } else if (tabName === 'system') {
      renderSystem();
    } else if (tabName === 'audio') {
      renderAudio();
      send('requestAudio');
    } else if (tabName === 'network' || tabName === 'mado') {
      renderNetwork();
    }

    const targetW = Math.min(780, window.innerWidth - 20);
    const targetH = Math.ceil((inner ? inner.offsetHeight : 380)) + 4;

    if (!wasHubOpen) {
      // Liquid Dynamic-Island / Notch unfold starting from #island-center's exact pill!
      hub.dataset.targetW = String(targetW);
      hub.dataset.targetH = String(targetH);
      hub.style.transition = 'none';
      hub.style.setProperty('--morph-w', `${islandW}px`);
      hub.classList.add('collapsed');
      // Expand Win32 region ONCE to full target size before morphing -> zero stalls/clipping!
      send('popoverChanged', { open: true, which: targetKey });
      syncShapeNow(true);
      void hub.offsetWidth; // commit starting collapsed state
      hub.style.transition = '';
      hub.classList.remove('collapsed');
      hub.style.width = `${targetW}px`;
      hub.style.height = `${targetH}px`;
      if (center) center.classList.add('morphed');
      positionHubTabPill(tabName, true);
    } else {
      // Smooth height morph when switching tabs while already unfolded
      positionHubTabPill(tabName, false);
      send('popoverChanged', { open: true, which: targetKey });
      syncHubHeight(false);
    }
  }

  function openSearch(preloaded) {
    if (activeSurface === 'search') {
      closeAll();
      return;
    }
    closeAll(true);
    $('search-modal').classList.remove('hidden');
    activeSurface = 'search';
    const inp = $('search-input');
    inp.value = '';
    searchIdx = 0;
    if (preloaded && Array.isArray(preloaded.items)) {
      renderSearchResults({ seq: searchSeq, items: preloaded.items });
    } else {
      requestSearch('');
    }
    send('popoverChanged', { open: true, which: 'search' });
    syncShapeNow();
    inp.focus();
    inp.select();
    requestAnimationFrame(() => {
      inp.focus();
      syncShapeNow();
    });
    setTimeout(() => inp.focus(), 45);
  }

  function openCompact(popName, anchorEl) {
    if (activeSurface === popName) {
      closeAll();
      return;
    }
    closeAll(true);
    const el = $(`pop-${popName}`);
    if (!el) return;
    el.classList.remove('hidden');
    if (anchorEl) {
      anchorEl.classList.add('active');
    }
    // Always align flush-right (10px) with the right edge of the bar & GlazeWM outer_gap
    el.style.right = '10px';
    if (popName === 'tray') renderTrayDrawer();
    else if (popName === 'power') renderPower();
    activeSurface = popName;
    send('popoverChanged', { open: true, which: popName });
    syncShapeNow(true);
  }

  function openAppContext(app, x) {
    closeAll(true);
    ctxApp = app;
    $('ctx-title').textContent = app.title || app.exe || 'Aplicación';
    const menu = $('app-ctx');
    menu.style.left = `${Math.max(10, Math.min(window.innerWidth - 224, x - 20))}px`;
    menu.classList.remove('hidden');
    activeSurface = 'ctx';
    send('popoverChanged', { open: true, which: 'ctx' });
    syncShapeNow();
  }

  // ==================== CUSTOM POINTER-CAPTURE SLIDER ====================
  function bindRangeSlider(el, onInput, onCommit) {
    if (el.dataset.bound) return;
    el.dataset.bound = '1';

    const updateFromClientX = (clientX, commit) => {
      const rect = el.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
      const pct = Math.round(ratio * 100);
      setSliderVisual(el, pct);
      onInput(pct);
      if (commit && onCommit) onCommit(pct);
    };

    el.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      el.setPointerCapture(e.pointerId);
      updateFromClientX(e.clientX, false);
    });
    el.addEventListener('pointermove', (e) => {
      if (!el.hasPointerCapture(e.pointerId)) return;
      updateFromClientX(e.clientX, false);
    });
    el.addEventListener('pointerup', (e) => {
      if (!el.hasPointerCapture(e.pointerId)) return;
      el.releasePointerCapture(e.pointerId);
      updateFromClientX(e.clientX, true);
    });
    el.addEventListener('pointercancel', (e) => {
      if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
      if (onCommit) onCommit(Number(el.dataset.value || 0));
    });
  }

  function setSliderVisual(el, pct) {
    const v = Math.max(0, Math.min(100, Math.round(pct)));
    el.dataset.value = String(v);
    const fill = el.querySelector('.oled-range-fill');
    if (fill) fill.style.width = `${v}%`;
  }

  // ==================== FORMATTERS & SVG HELPERS ====================
  function quotaColor(usedPct) {
    if (usedPct == null) return 'var(--text-muted)';
    if (usedPct >= 85) return 'var(--red)';
    if (usedPct >= 65) return 'var(--orange)';
    if (usedPct >= 40) return 'var(--gold)';
    return 'var(--green)';
  }

  function fmtTokens(n) {
    const v = Number(n || 0);
    if (v >= 1_000_000) return `${(v / 1_000_000).toFixed(1)}M`;
    if (v >= 1_000) return `${(v / 1_000).toFixed(1)}k`;
    return String(Math.round(v));
  }

  function fmtUptime(sec) {
    if (!sec || sec <= 0) return 'activo --';
    const d = Math.floor(sec / 86400);
    const h = Math.floor((sec % 86400) / 3600);
    const m = Math.floor((sec % 3600) / 60);
    if (d > 0) return `activo ${d}d ${h}h`;
    if (h > 0) return `activo ${h} h, ${m} min`;
    return `activo ${m} min`;
  }

  function fmtReset(raw) {
    if (!raw) return '';
    const ms = Date.parse(raw);
    if (Number.isNaN(ms)) return String(raw);
    const diff = Math.max(0, ms - Date.now());
    const mins = Math.floor(diff / 60000);
    const hrs = Math.floor(mins / 60);
    const days = Math.floor(hrs / 24);
    if (days >= 2) return `${days}d ${hrs % 24}h`;
    if (days === 1) return `1d ${hrs % 24}h`;
    if (hrs > 0) return `${hrs}h ${mins % 60}m`;
    return `${mins}m`;
  }

  function escHtml(s) {
    return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  function buildSparkSvg(svgEl, hist, strokeColor) {
    const arr = Array.isArray(hist) ? hist.map(Number).filter((n) => !Number.isNaN(n)) : [];
    const W = 220, H = 44;
    if (arr.length < 2 || Math.max(...arr) <= 0.01) {
      svgEl.innerHTML = `<line x1="2" y1="${H - 6}" x2="${W - 2}" y2="${H - 6}" stroke="rgba(255,255,255,0.14)" stroke-width="1.5" stroke-dasharray="2 5"/>`;
      return;
    }
    const maxV = Math.max(...arr, 1);
    const minV = Math.min(...arr, 0);
    const span = Math.max(maxV - minV, 1);
    const pts = arr.map((v, i) => {
      const x = (i / (arr.length - 1)) * (W - 6) + 3;
      const y = H - 6 - ((v - minV) / span) * (H - 12);
      return [x, y];
    });
    const d = pts.map((p, i) => `${i === 0 ? 'M' : 'L'}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(' ');
    const area = `${d} L${pts[pts.length - 1][0].toFixed(1)},${H} L${pts[0][0].toFixed(1)},${H} Z`;
    const gid = `sg_${svgEl.id}`;
    svgEl.innerHTML = `
      <defs>
        <linearGradient id="${gid}" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="${strokeColor}" stop-opacity="0.28"/>
          <stop offset="100%" stop-color="${strokeColor}" stop-opacity="0"/>
        </linearGradient>
      </defs>
      <path d="${area}" fill="url(#${gid})"/>
      <path d="${d}" fill="none" stroke="${strokeColor}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
    `;
  }

  function buildDualChart(svgEl, cpuHist, gpuHist) {
    const W = 580, H = 76;
    const toPath = (arr) => {
      const a = Array.isArray(arr) && arr.length >= 2 ? arr : [0, 0];
      return a.map((v, i) => {
        const x = (i / (a.length - 1)) * W;
        const y = H - 6 - (Math.max(0, Math.min(100, Number(v) || 0)) / 100) * (H - 14);
        return `${i === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`;
      }).join(' ');
    };
    const pCpu = toPath(cpuHist);
    const pGpu = toPath(gpuHist);
    svgEl.innerHTML = `
      <defs>
        <linearGradient id="cgCpu" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#d8a657" stop-opacity="0.24"/>
          <stop offset="100%" stop-color="#d8a657" stop-opacity="0"/>
        </linearGradient>
        <linearGradient id="cgGpu" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#a9b665" stop-opacity="0.2"/>
          <stop offset="100%" stop-color="#a9b665" stop-opacity="0"/>
        </linearGradient>
      </defs>
      <line x1="0" y1="${H * 0.33}" x2="${W}" y2="${H * 0.33}" stroke="rgba(255,255,255,0.04)" stroke-dasharray="3 5"/>
      <line x1="0" y1="${H * 0.66}" x2="${W}" y2="${H * 0.66}" stroke="rgba(255,255,255,0.04)" stroke-dasharray="3 5"/>
      <path d="${pCpu} L${W},${H} L0,${H} Z" fill="url(#cgCpu)"/>
      <path d="${pGpu} L${W},${H} L0,${H} Z" fill="url(#cgGpu)"/>
      <path d="${pCpu}" fill="none" stroke="#d8a657" stroke-width="2" stroke-linejoin="round"/>
      <path d="${pGpu}" fill="none" stroke="#a9b665" stroke-width="2" stroke-linejoin="round"/>
    `;
  }

  // ==================== RENDERERS ====================
  function renderBar() {
    if (!state) return;

    // Clock & Date
    $('bar-clock').textContent = state.clock || '00:00';
    $('bar-date').textContent = state.dateShort || '---';

    // Media in Center Island + Ambient Cover Glow + Timeline Progress
    const m = state.media || {};
    const mWrap = $('bar-media-wrap');
    if (m.title) {
      mWrap.classList.remove('hidden');
      $('bar-media-text').textContent = m.artist ? `${m.title} · ${m.artist}` : m.title;
      const art = $('bar-art');
      if (m.thumb) {
        art.src = m.thumb;
        art.classList.remove('hidden');
      } else {
        art.classList.add('hidden');
      }
      $('bar-eq').classList.toggle('playing', !!m.playing);
      if (m.thumb !== lastCoverThumb) {
        lastCoverThumb = m.thumb || '';
        sampleCoverGlow(lastCoverThumb);
      }
      mediaPosBase = Number(m.pos || 0);
      mediaDurBase = Number(m.dur || 0);
      mediaIsPlaying = !!m.playing;
      mediaLastSyncMs = Date.now();
    } else {
      mWrap.classList.add('hidden');
      if (lastCoverThumb !== '') {
        lastCoverThumb = '';
        sampleCoverGlow('');
      }
      mediaDurBase = 0;
      mediaIsPlaying = false;
    }
    updateMediaProgressVisual();

    // Live Weather in Center Island
    const w = state.weather;
    const wWrap = $('bar-weather-wrap');
    if (w && w.temp != null) {
      const wi = weatherInfo(w.code, w.isDay);
      wWrap.classList.remove('hidden');
      $('bar-weather-ic').innerHTML = wi.svg;
      $('bar-weather-temp').textContent = `${w.temp}°`;
    } else {
      wWrap.classList.add('hidden');
    }

    // Apps Dock (with strict DOM diff + drag-reorder)
    const apps = state.apps || [];
    const dock = $('apps-dock');
    const appsSig = apps.map((a) => `${a.key}:${a.hwnd}:${a.active ? 1 : 0}:${a.minimized ? 1 : 0}:${a.icon ? 1 : 0}`).join('|');
    if (dock.dataset.sig !== appsSig) {
      dock.dataset.sig = appsSig;
      dock.innerHTML = '';
      apps.forEach((a) => {
        const btn = document.createElement('button');
        btn.className = `app-btn${a.active ? ' active' : ''}${a.minimized ? ' minimized' : ''}`;
        btn.title = a.title || a.exe;
        btn.draggable = true;
        btn.dataset.key = a.key;
        if (a.icon) {
          const img = document.createElement('img');
          img.src = a.icon;
          btn.appendChild(img);
        } else {
          const sp = document.createElement('span');
          sp.className = 'app-fb';
          sp.textContent = (a.exe || '?').slice(0, 1).toUpperCase();
          btn.appendChild(sp);
        }
        btn.addEventListener('click', () => send('appFocus', { hwnd: a.hwnd }));
        btn.addEventListener('contextmenu', (e) => {
          e.preventDefault();
          openAppContext(a, e.clientX);
        });
        btn.addEventListener('dragstart', (e) => {
          e.dataTransfer.setData('text/plain', a.key);
        });
        btn.addEventListener('dragover', (e) => {
          e.preventDefault();
          btn.classList.add('drag-over');
        });
        btn.addEventListener('dragleave', () => btn.classList.remove('drag-over'));
        btn.addEventListener('drop', (e) => {
          e.preventDefault();
          btn.classList.remove('drag-over');
          const fromKey = e.dataTransfer.getData('text/plain');
          if (!fromKey || fromKey === a.key) return;
          const keys = (state.apps || []).map((x) => x.key);
          const fi = keys.indexOf(fromKey);
          const ti = keys.indexOf(a.key);
          if (fi >= 0 && ti >= 0) {
            keys.splice(ti, 0, keys.splice(fi, 1)[0]);
            send('reorderApps', { order: keys });
          }
        });
        dock.appendChild(btn);
      });
    }

    // Logo version ("mado" or "akita")
    const logoStyle = state.logoStyle === 'akita' ? 'akita' : 'mado';
    $('btn-start').dataset.logo = logoStyle;
    const lm = $('logo-opt-mado');
    const la = $('logo-opt-akita');
    if (lm) lm.classList.toggle('active', logoStyle === 'mado');
    if (la) la.classList.toggle('active', logoStyle === 'akita');

    // AI Quotas in bar: FULL 5h / 7d (and 30d for OpenCode Go) strictly % CONSUMIDO
    const q = state.quotas || {};
    const setQ = (id, val) => {
      const el = $(id);
      if (!el) return;
      el.textContent = val != null ? `${val}%` : '--%';
      el.style.color = quotaColor(val);
    };
    setQ('bar-agy-5h', q.agy5h);
    setQ('bar-agy-7d', q.agy7d);
    setQ('bar-oc-5h', q.oc5h);
    setQ('bar-oc-7d', q.oc7d);
    setQ('bar-oc-30d', q.oc30d);
    setQ('bar-codex-5h', q.codex5h);
    setQ('bar-codex-7d', q.codex7d);

    // Live Local AI pill in right island (Qwen logo + live tok/s, prefill & VRAM)
    const lai = state.localAi || {};
    const laiBtn = $('btn-lai');
    const laiDot = $('bar-lai-dot');
    const laiRate = $('bar-lai-rate');
    if (laiBtn) {
      const isLoaded = lai.state === 'loaded';
      const isLoading = lai.state === 'loading';
      const visible = isLoaded || isLoading;
      laiBtn.classList.toggle('hidden', !visible);
      laiBtn.classList.toggle('loading', isLoading);
      if (visible) {
        const pfTokS = Number(lai.prefill?.tokS || 0);
        const gnTokS = Number(lai.gen?.tokS || 0);
        const port = lai.port || (lai.engine === 'tintero' ? 8085 : 8080);
        const vramGb = lai.gpu && lai.gpu.usedGb != null ? Number(lai.gpu.usedGb) : null;
        if (laiDot) {
          laiDot.classList.toggle('loading', isLoading);
          laiDot.classList.toggle('busy', isLoaded && !!lai.processing);
        }
        if (laiRate) {
          let nextHtml = '';
          if (isLoading) {
            nextHtml = 'Cargando…';
          } else {
            const genPart = `<span class="lai-gen">${gnTokS.toFixed(1)}</span><span class="lai-u">t/s</span>`;
            if (pfTokS > 0) {
              nextHtml = `${genPart}<span class="lai-sep">·</span><span class="lai-pf-k">P</span><span class="lai-pf">${Math.round(pfTokS)}</span>`;
            } else if (vramGb != null && vramGb > 0) {
              nextHtml = `${genPart}<span class="lai-sep">·</span><span class="lai-vram">${vramGb.toFixed(1)}G</span>`;
            } else {
              nextHtml = genPart;
            }
          }
          if (laiRate.dataset.sig !== nextHtml) {
            laiRate.dataset.sig = nextHtml;
            laiRate.innerHTML = nextHtml;
          }
        }
        const vramTxt = vramGb != null ? ` · ${vramGb.toFixed(1)} GB VRAM` : '';
        laiBtn.title = isLoading
          ? `Qwen · Cargando ${lai.activeName || 'IA Local'} (:${port})`
          : `${lai.activeName || 'Qwen'} (:${port})${vramTxt}\nDecode: ${gnTokS.toFixed(1)} tok/s · Prefill: ${pfTokS.toFixed(1)} tok/s`;
      }
    }

    // Audio volume in bar
    const aud = state.audio || {};
    $('bar-vol-val').textContent = aud.muted ? 'MUTE' : `${aud.volume ?? 0}%`;
    $('bar-vol-val').style.color = aud.muted ? 'var(--red)' : 'var(--text)';

    // Mouse battery
    const mb = state.mouseBattery;
    if (mb && mb.level != null) {
      $('bar-mouse').classList.remove('hidden');
      $('bar-mouse-val').textContent = `${mb.level}%${mb.charging ? '⚡' : ''}`;
    } else {
      $('bar-mouse').classList.add('hidden');
    }

    // Language
    $('bar-lang').textContent = state.lang || 'ES';

    // Pinned tray icons (compare full icon string so live badge changes like Discord red dot ALWAYS update!)
    const pinnedKeys = new Set(state.trayPinned || []);
    const pinnedItems = (state.tray || []).filter((t) => pinnedKeys.has(t.key));
    const trayBox = $('tray-pinned');
    const traySig = pinnedItems.map((t) => `${t.key}:${t.icon || ''}:${t.tip || ''}`).join('|');
    if (trayBox.dataset.sig !== traySig) {
      trayBox.dataset.sig = traySig;
      trayBox.innerHTML = '';
      pinnedItems.forEach((t) => {
        const b = document.createElement('button');
        b.className = 'tray-btn';
        const tipText = (t.tip || t.tooltip || t.exe || t.name || 'Tray').split('\n')[0].trim();
        b.title = tipText;
        if (t.icon) {
          const im = document.createElement('img');
          im.src = t.icon;
          b.appendChild(im);
        } else {
          const ph = document.createElement('span');
          ph.className = 'tray-fallback-dot';
          ph.textContent = (tipText[0] || '•').toUpperCase();
          b.appendChild(ph);
        }
        b.addEventListener('click', (e) => {
          const r = b.getBoundingClientRect();
          send('trayClick', { key: t.key, button: 'left', tip: tipText, x: r.left + r.width / 2 });
        });
        b.addEventListener('contextmenu', (e) => {
          e.preventDefault();
          const r = b.getBoundingClientRect();
          send('trayClick', { key: t.key, button: 'right', tip: tipText, x: r.left + r.width / 2 });
        });
        trayBox.appendChild(b);
      });
    }
    // Keep island regions exact as dynamic widths change (media title, apps dock, weather)
    syncShapeNow();
  }

  function renderResumen() {
    if (!state) return;
    $('h-clock').textContent = state.clock || '00:00';
    $('h-date').textContent = state.dateFull || '---';

    const w = state.weather;
    const wCard = $('h-weather-card');
    if (w && w.temp != null) {
      const wi = weatherInfo(w.code, w.isDay);
      wCard.classList.remove('hidden');
      $('h-w-ic').innerHTML = wi.svg;
      $('h-w-temp').textContent = `${w.temp}°`;
      $('h-w-desc').textContent = `${wi.desc}${w.city ? ' · ' + w.city : ''}`;
      $('h-w-meta').textContent = `Sens. ${w.feels}° · ${w.low}°/${w.high}° · ${w.humidity}%`;
    } else {
      wCard.classList.add('hidden');
    }

    const m = state.media || {};
    $('h-title').textContent = m.title || 'Sin reproducción';
    $('h-artist').textContent = m.artist || 'Reproduce música o vídeo';
    const art = $('h-art');
    const ph = $('h-art-ph');
    if (m.thumb) {
      art.src = m.thumb;
      art.classList.remove('hidden');
      ph.classList.add('hidden');
    } else {
      art.classList.add('hidden');
      ph.classList.remove('hidden');
    }
    const playSvg = m.playing
      ? '<rect x="6" y="4" width="4" height="16" rx="1" fill="currentColor" stroke="none"/><rect x="14" y="4" width="4" height="16" rx="1" fill="currentColor" stroke="none"/>'
      : '<path d="M7 4l13 8-13 8V4z" fill="currentColor" stroke="none"/>';
    $('m-play-ic').innerHTML = playSvg;
    $('am-play-ic').innerHTML = playSvg;

    renderTodos(state.todos);
  }

  function pad2(n) { return String(n).padStart(2, '0'); }
  function dateKey(y, m, d) { return `${y}-${pad2(m + 1)}-${pad2(d)}`; }
  function fmtDueBadge(due) {
    if (!due || due.length < 10) return '';
    const [ymd, hm] = due.split('T');
    const parts = ymd.split('-');
    const mons = ['ene','feb','mar','abr','may','jun','jul','ago','sep','oct','nov','dic'];
    const mon = mons[Math.max(0, Math.min(11, Number(parts[1]) - 1))] || '';
    return `${Number(parts[2])} ${mon}${hm ? ' · ' + hm : ''}`;
  }

  function buildMonthCells(y, m, todayKey, dueDays) {
    const frag = document.createDocumentFragment();
    const first = new Date(y, m, 1);
    const startDow = (first.getDay() + 6) % 7;
    const daysInMon = new Date(y, m + 1, 0).getDate();
    const daysInPrev = new Date(y, m, 0).getDate();
    for (let i = 0; i < 42; i++) {
      let cy = y, cm = m, dayNum, other = false;
      if (i < startDow) {
        dayNum = daysInPrev - startDow + i + 1;
        other = true;
        cm = m - 1; if (cm < 0) { cm = 11; cy -= 1; }
      } else if (i >= startDow + daysInMon) {
        dayNum = i - startDow - daysInMon + 1;
        other = true;
        cm = m + 1; if (cm > 11) { cm = 0; cy += 1; }
      } else {
        dayNum = i - startDow + 1;
      }
      const dk = dateKey(cy, cm, dayNum);
      const cell = document.createElement('button');
      cell.type = 'button';
      cell.className = `cal-cell${other ? ' other' : ''}${dk === todayKey ? ' today' : ''}${dk === selectedDayKey ? ' selected' : ''}${dueDays.has(dk) ? ' has-due' : ''}`;
      cell.textContent = String(dayNum);
      cell.addEventListener('click', () => {
        selectedDayKey = selectedDayKey === dk ? '' : dk;
        renderCalendar();
        renderTodos(state && state.todos);
        if (calLarge) syncHubHeight(true);
      });
      frag.appendChild(cell);
    }
    return frag;
  }

  function renderCalendar() {
    const months = ['Enero','Febrero','Marzo','Abril','Mayo','Junio','Julio','Agosto','Septiembre','Octubre','Noviembre','Diciembre'];
    const y = calDate.getFullYear();
    const m = calDate.getMonth();

    const todoList = (state && state.todos && Array.isArray(state.todos.todos)) ? state.todos.todos : [];
    const dueDays = new Set(todoList.filter((t) => !t.done && t.due && t.due.length >= 10).map((t) => t.due.slice(0, 10)));

    const today = new Date();
    const todayKey = dateKey(today.getFullYear(), today.getMonth(), today.getDate());
    const todayY = today.getFullYear();
    const todayM = today.getMonth();
    const calSig = `${calLarge ? 'multi' : 'single'}-${y}-${m}-${todayKey}-${selectedDayKey}-${[...dueDays].sort().join(',')}`;

    const multi = $('cal-multi');
    const multiFoot = $('cal-multi-foot');
    const jumpToday = $('cal-jump-today');

    if (calLarge) {
      const endDate = new Date(y, m + 5, 1);
      const ey = endDate.getFullYear();
      const em = endDate.getMonth();
      $('cal-month').textContent = ey === y
        ? `${months[m]} — ${months[em]} ${y}`
        : `${months[m]} ${y} — ${months[em]} ${ey}`;
      if (jumpToday) jumpToday.classList.remove('hidden');
      if (multi) multi.classList.remove('hidden');

      if (multi && multi.dataset.sig !== calSig) {
        multi.dataset.sig = calSig;
        multi.innerHTML = '';
        const dows = ['L','M','X','J','V','S','D'];
        for (let offset = 0; offset < 6; offset++) {
          const d = new Date(y, m + offset, 1);
          const my = d.getFullYear();
          const mm = d.getMonth();
          const card = document.createElement('div');
          card.className = `cal-mini-card${my === todayY && mm === todayM ? ' current-month' : ''}`;

          const hdr = document.createElement('div');
          hdr.className = 'cal-mini-title';
          hdr.innerHTML = `<span>${months[mm]}</span><span class="cal-mini-year">${my}</span>`;
          card.appendChild(hdr);

          const dowEl = document.createElement('div');
          dowEl.className = 'cal-mini-dow';
          dowEl.innerHTML = dows.map((ch) => `<span>${ch}</span>`).join('');
          card.appendChild(dowEl);

          const mGrid = document.createElement('div');
          mGrid.className = 'cal-mini-grid';
          mGrid.appendChild(buildMonthCells(my, mm, todayKey, dueDays));
          card.appendChild(mGrid);

          multi.appendChild(card);
        }
      }

      if (multiFoot) {
        if (selectedDayKey) {
          const dayItems = todoList.filter((t) => !t.done && (t.due || '').startsWith(selectedDayKey));
          $('cal-multi-info').textContent = dayItems.length
            ? `${fmtDueBadge(selectedDayKey)} · ${dayItems.length} recordatorio${dayItems.length === 1 ? '' : 's'} pendiente${dayItems.length === 1 ? '' : 's'}`
            : `${fmtDueBadge(selectedDayKey)} · Sin recordatorios pendientes`;
          multiFoot.classList.remove('hidden');
        } else {
          multiFoot.classList.add('hidden');
        }
      }

      updateDuePickerChip();
      return;
    }

    $('cal-month').textContent = `${months[m]} ${y}`;
    if (jumpToday) jumpToday.classList.add('hidden');
    if (multi) multi.classList.add('hidden');
    if (multiFoot) multiFoot.classList.add('hidden');

    const grid = $('cal-grid');
    if (grid.dataset.sig === calSig) {
      updateDuePickerChip();
      return;
    }
    grid.dataset.sig = calSig;
    grid.innerHTML = '';
    grid.appendChild(buildMonthCells(y, m, todayKey, dueDays));
    updateDuePickerChip();
  }

  function updateDuePickerChip() {
    const dateInp = $('todo-date');
    const clr = $('todo-clear-due');
    const flt = $('todo-filter-all');
    const hdr = $('todo-day-title');
    if (dateInp && document.activeElement !== dateInp) {
      dateInp.value = selectedDayKey || '';
    }
    const hasDate = Boolean(selectedDayKey || (dateInp && dateInp.value) || ($('todo-time') && $('todo-time').value));
    if (clr) clr.classList.toggle('hidden', !hasDate);
    if (flt) flt.classList.toggle('hidden', !selectedDayKey);
    if (hdr) hdr.textContent = selectedDayKey ? fmtDueBadge(selectedDayKey) : 'Recordatorios';
  }

  function renderTodos(todosPayload) {
    const all = (todosPayload && Array.isArray(todosPayload.todos)) ? todosPayload.todos : [];
    const list = selectedDayKey
      ? all.filter((t) => (t.due || '').startsWith(selectedDayKey))
      : all;
    const openCount = list.filter((t) => !t.done).length;
    $('todo-count').textContent = String(openCount);
    const box = $('todo-list');
    // Don't destroy active inline editor while user is typing!
    if (editingTodoId && box.querySelector('.todo-item.editing')) return;
    const sig = `${selectedDayKey}|${editingTodoId}|${JSON.stringify(list)}`;
    if (box.dataset.sig === sig) return;
    box.dataset.sig = sig;
    if (!list.length) {
      box.innerHTML = `<div class="todo-empty">${selectedDayKey ? 'Sin recordatorios para este día' : 'Sin recordatorios pendientes'}</div>`;
      return;
    }
    box.innerHTML = '';
    const nowIso = new Date(Date.now() - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 16);
    list.forEach((t) => {
      const row = document.createElement('div');
      if (editingTodoId === t.id) {
        row.className = 'todo-item editing';
        const curDate = (t.due && t.due.length >= 10) ? t.due.slice(0, 10) : '';
        const curTime = (t.due && t.due.length >= 16) ? t.due.slice(11, 16) : '';
        row.innerHTML = `
          <input class="todo-edit-inp" type="text" value="${escHtml(t.text)}">
          <div class="todo-edit-foot">
            <input class="todo-date-inp e-date" type="date" value="${escHtml(curDate)}">
            <input class="todo-time-inp e-time" type="time" value="${escHtml(curTime)}">
          </div>
          <div class="todo-edit-foot">
            <button type="button" class="todo-save-btn">Guardar</button>
            <button type="button" class="todo-cancel-btn">Cancelar</button>
          </div>
        `;
        const txtEl = row.querySelector('.todo-edit-inp');
        const dEl = row.querySelector('.e-date');
        const tEl = row.querySelector('.e-time');
        const commit = () => {
          const newTxt = txtEl.value.trim();
          if (!newTxt) return;
          const dVal = dEl.value;
          const tmVal = tEl.value || '09:00';
          const newDue = dVal ? `${dVal}T${tmVal.slice(0, 5)}` : '';
          editingTodoId = '';
          box.dataset.sig = '';
          send('todoUpdate', { id: t.id, text: newTxt, due: newDue });
        };
        [txtEl, dEl, tEl].forEach((el) => el.addEventListener('pointerdown', () => send('setFocus', { focus: true })));
        txtEl.addEventListener('keydown', (e) => {
          if (e.key === 'Enter') { e.preventDefault(); commit(); }
          else if (e.key === 'Escape') { e.preventDefault(); editingTodoId = ''; box.dataset.sig = ''; renderTodos(state && state.todos); }
        });
        row.querySelector('.todo-save-btn').addEventListener('click', commit);
        row.querySelector('.todo-cancel-btn').addEventListener('click', () => {
          editingTodoId = '';
          box.dataset.sig = '';
          renderTodos(state && state.todos);
        });
        box.appendChild(row);
        setTimeout(() => { send('setFocus', { focus: true }); txtEl.focus(); txtEl.select(); }, 15);
        return;
      }

      row.className = `todo-item${t.done ? ' done' : ''}`;
      row.draggable = true;
      row.dataset.id = t.id;
      const dueStr = fmtDueBadge(t.due);
      const isOverdue = !t.done && t.due && t.due.length === 16 && t.due < nowIso;
      row.innerHTML = `
        <span class="todo-grip">⋮⋮</span>
        <button class="todo-chk">${t.done ? '✓' : ''}</button>
        <div class="todo-body">
          <span class="todo-txt">${escHtml(t.text)}</span>
          ${dueStr ? `<span class="todo-due-tag${isOverdue ? ' overdue' : ''}">${escHtml(dueStr)}</span>` : ''}
        </div>
        <div class="todo-acts">
          <button class="todo-edit-btn">✎</button>
          <button class="todo-del">×</button>
        </div>
      `;
      row.querySelector('.todo-chk').addEventListener('click', () => send('todoToggle', { id: t.id }));
      row.querySelector('.todo-body').addEventListener('dblclick', () => {
        editingTodoId = t.id;
        box.dataset.sig = '';
        renderTodos(state && state.todos);
      });
      row.querySelector('.todo-edit-btn').addEventListener('click', (e) => {
        e.stopPropagation();
        editingTodoId = t.id;
        box.dataset.sig = '';
        renderTodos(state && state.todos);
      });
      row.querySelector('.todo-del').addEventListener('click', (e) => {
        e.stopPropagation();
        send('todoDelete', { id: t.id });
      });
      // Drag-and-drop reorder
      row.addEventListener('dragstart', (e) => {
        e.dataTransfer.setData('text/todo-id', t.id);
      });
      row.addEventListener('dragover', (e) => {
        e.preventDefault();
        row.classList.add('drag-over');
      });
      row.addEventListener('dragleave', () => row.classList.remove('drag-over'));
      row.addEventListener('drop', (e) => {
        e.preventDefault();
        row.classList.remove('drag-over');
        const fromId = e.dataTransfer.getData('text/todo-id');
        if (!fromId || fromId === t.id) return;
        const curIds = all.map((x) => x.id);
        const fi = curIds.indexOf(fromId);
        const ti = curIds.indexOf(t.id);
        if (fi >= 0 && ti >= 0) {
          curIds.splice(ti, 0, curIds.splice(fi, 1)[0]);
          send('todoReorder', { order: curIds });
        }
      });
      box.appendChild(row);
    });
  }

  function checkDueReminders(todosPayload) {
    const all = (todosPayload && Array.isArray(todosPayload.todos)) ? todosPayload.todos : [];
    const nowLocal = new Date();
    const nowKey = `${nowLocal.getFullYear()}-${pad2(nowLocal.getMonth() + 1)}-${pad2(nowLocal.getDate())}T${pad2(nowLocal.getHours())}:${pad2(nowLocal.getMinutes())}`;
    all.forEach((t) => {
      if (!t.done && t.due && t.due === nowKey && !firedReminders.has(t.id)) {
        firedReminders.add(t.id);
        showToast('Recordatorio', t.text);
      }
    });
  }

  function renderAiQuotas() {
    if (!state) return;
    const q = state.quotas || {};
    const agyWindows = (q.agyWindows && q.agyWindows.length) ? q.agyWindows : [
      { label: '7d', used: q.agy7d, reset: '' },
      { label: '5h', used: q.agy5h, reset: '' },
    ];
    const ocWindows = (q.ocWindows && q.ocWindows.length) ? q.ocWindows : [
      { label: '7d', used: q.oc7d, reset: '' },
      { label: '5h', used: q.oc5h, reset: '' },
      { label: '30d', used: q.oc30d, reset: '' },
    ];
    const codexWindows = (q.codexWindows && q.codexWindows.length) ? q.codexWindows : [
      { label: '7d', used: q.codex7d, reset: '' },
      { label: '5h', used: q.codex5h, reset: '' },
    ];
    const pickWin = (wins, re, fallback) => {
      const found = wins.find((w) => re.test(String(w.label || '')));
      return {
        value: found && found.used != null ? found.used : fallback,
        reset: found && found.reset ? fmtReset(found.reset) : '',
      };
    };
    const agy7 = pickWin(agyWindows, /7d|seman|week/i, q.agy7d);
    const agy5 = pickWin(agyWindows, /5h/i, q.agy5h);
    const oc7 = pickWin(ocWindows, /7d|seman|week/i, q.oc7d);
    const oc5 = pickWin(ocWindows, /5h/i, q.oc5h);
    const cx7 = pickWin(codexWindows, /7d|seman|week/i, q.codex7d);
    const cx5 = pickWin(codexWindows, /5h/i, q.codex5h);
    const cards = [
      {
        name: 'Antigravity',
        accent: 'var(--aqua)',
        rings: [
          { tag: 'Semanal · 7d', value: agy7.value, reset: agy7.reset },
          { tag: '5 horas · 5h', value: agy5.value, reset: agy5.reset },
        ],
        windows: agyWindows,
      },
      {
        name: 'OpenCode Go',
        accent: 'var(--purple)',
        logo: OPENCODE_LOGO_PNG,
        rings: [
          { tag: 'Semanal · 7d', value: oc7.value, reset: oc7.reset },
          { tag: '5 horas · 5h', value: oc5.value, reset: oc5.reset },
        ],
        windows: ocWindows,
      },
      {
        name: 'Codex',
        accent: 'var(--green)',
        logo: CODEX_LOGO_PNG,
        rings: [
          { tag: 'Semanal · 7d', value: cx7.value, reset: cx7.reset },
          { tag: '5 horas · 5h', value: cx5.value, reset: cx5.reset },
        ],
        windows: codexWindows,
      },
    ];

    const grid = $('ai-donuts-grid');
    const sig = JSON.stringify(cards);
    if (grid.dataset.sig !== sig) {
      grid.dataset.sig = sig;
      const C = 2 * Math.PI * 44; // r=44
      const renderRing = (r) => {
        const hasVal = r.value != null;
        const pct = hasVal ? Math.max(0, Math.min(100, Number(r.value))) : 0;
        const offset = C * (1 - pct / 100);
        const col = hasVal ? quotaColor(pct) : 'var(--text-muted)';
        return `
          <div class="donut-item">
            <span class="donut-tag">${escHtml(r.tag)}</span>
            <div class="donut-wrap">
              <svg class="donut-svg" viewBox="0 0 108 108">
                <circle class="donut-bg" cx="54" cy="54" r="44"/>
                <circle class="donut-fg" cx="54" cy="54" r="44" style="stroke:${col};stroke-dasharray:${C.toFixed(2)};stroke-dashoffset:${offset.toFixed(2)}"/>
              </svg>
              <div class="donut-center">
                <span class="donut-pct">${hasVal ? `${pct}%` : '--'}</span>
                <span class="donut-sub">usado</span>
              </div>
            </div>
            <span class="donut-caption">${r.reset ? `↻ ${escHtml(r.reset)}` : ''}</span>
          </div>
        `;
      };

      grid.innerHTML = cards.map((c) => {
        const rows = c.windows.map((w) => {
          const u = w.used != null ? `${w.used}%` : '—';
          const wc = w.used != null ? quotaColor(w.used) : 'var(--text-muted)';
          return `
            <div class="ai-win-row">
              <span class="ai-win-lbl"><span class="ai-win-bar-mini" style="background:${wc}"></span>${escHtml(w.label)}</span>
              <span class="ai-win-vals"><span style="color:${wc};font-weight:700">${u}</span><span class="ai-win-reset">${escHtml(fmtReset(w.reset))}</span></span>
            </div>
          `;
        }).join('');

        return `
          <div class="ai-donut-card">
            <div class="ai-prov-title">${c.logo ? `<img class="ai-prov-logo" src="${c.logo}" alt="">` : `<span class="kicker-dot" style="background:${c.accent}"></span>`}${escHtml(c.name)}</div>
            <div class="ai-donuts-pair">
              ${c.rings.map(renderRing).join('')}
            </div>
            <div class="ai-win-rows">${rows}</div>
          </div>
        `;
      }).join('');
    }
  }

  function renderLocalAi() {
    if (!state) return;
    const lai = state.localAi || {};
    const st = lai.state || 'unloaded';
    const isLoaded = st === 'loaded';
    const isLoading = st === 'loading';

    const badge = $('lai-badge');
    badge.className = 'lai-bot-badge' + (isLoaded ? ' loaded' : isLoading ? ' loading' : '');

    const title = $('lai-state-title');
    title.className = 'lai-state-title' + (isLoaded ? ' loaded' : isLoading ? ' loading' : '');
    title.textContent = isLoaded ? 'Loaded' : isLoading ? 'Cargando...' : st === 'error' ? 'Error' : 'En espera';

    const gpu = lai.gpu || {};
    const activeModelId = lai.activeId || lai.selected;
    const modelName = lai.activeName || (lai.models || []).find((m) => m.id === activeModelId)?.name || activeModelId || 'Sin modelo';
    const vramTxt = gpu.usedGb != null && gpu.totalGb != null
      ? `${Number(gpu.usedGb).toFixed(1)} / ${Number(gpu.totalGb).toFixed(0)} GB VRAM`
      : 'GPU local';
    const portTag = (isLoaded || isLoading) && lai.port ? ` · :${lai.port}` : '';
    $('lai-state-sub').textContent = st === 'error' && lai.error
      ? lai.error
      : `${modelName}${portTag} · ${vramTxt}`;

    const toggleEl = $('lai-master-toggle');
    toggleEl.checked = isLoaded || isLoading;
    toggleEl.disabled = laiActionBusy;

    // Models strip (strict DOM diff)
    const models = Array.isArray(lai.models) ? lai.models : [];
    const mRow = $('lai-models-row');
    const mSig = models.map((m) => `${m.id}:${m.id === activeModelId ? 1 : 0}:${m.exists ? 1 : 0}`).join('|');
    if (mRow.dataset.sig !== mSig) {
      mRow.dataset.sig = mSig;
      mRow.innerHTML = '';
      models.forEach((m) => {
        const b = document.createElement('button');
        b.className = `model-pill${m.id === activeModelId ? ' selected' : ''}${m.exists ? '' : ' missing'}`;
        b.textContent = m.name || m.id;
        b.title = m.exists ? `${m.engine || 'llama.cpp'} · puerto ${m.port}` : 'Archivo GGUF no encontrado';
        b.addEventListener('click', () => send('localAiSelect', { id: m.id }));
        mRow.appendChild(b);
      });
    }

    // PREFILL & GENERATION telemetry
    const pf = lai.prefill || {};
    const gn = lai.gen || {};
    const pfTokS = Number(pf.tokS || 0);
    const gnTokS = Number(gn.tokS || 0);
    $('lai-prefill-val').textContent = pfTokS > 0 ? pfTokS.toFixed(1) : '0.0';
    $('lai-gen-val').textContent = gnTokS > 0 ? gnTokS.toFixed(1) : '0.0';
    $('lai-prefill-foot').textContent = `${fmtTokens(pf.total)} tok · ${fmtTokens(pf.reused)} reused`;
    $('lai-gen-foot').textContent = `último turno · ${fmtTokens(gn.total)} tok`;

    buildSparkSvg($('lai-prefill-svg'), pf.history, '#7daea3');
    buildSparkSvg($('lai-gen-svg'), gn.history, '#d8a657');

    // API bar + Load/Unload button
    $('lai-api-url').textContent = lai.apiDisplay || '127.0.0.1:8085/v1';
    const actBtn = $('lai-action-btn');
    actBtn.disabled = laiActionBusy;
    actBtn.textContent = laiActionBusy
      ? (laiPendingAction === 'stop' ? 'Apagando…' : 'Cargando…')
      : (isLoaded || isLoading) ? 'Unload' : 'Load';
    actBtn.classList.toggle('loaded', isLoaded || isLoading);
  }

  function renderSystem() {
    if (!state) return;
    const sd = state.sysDetail || {};
    const gpu = sd.gpu || (state.localAi && state.localAi.gpu) || {};

    $('sys-uptime').textContent = fmtUptime(sd.uptime);

    // CPU Ring
    const cpuPct = Math.max(0, Math.min(100, Math.round(state.cpu || 0)));
    const C = 2 * Math.PI * 35; // 219.91
    $('sys-cpu-ring').style.strokeDashoffset = (C * (1 - cpuPct / 100)).toFixed(2);
    $('sys-cpu-pct').textContent = `${cpuPct}%`;
    const cpuClean = (sd.cpuName || 'CPU').replace(/12-Core Processor|Processor|\(R\)|\(TM\)|AMD /gi, '').trim();
    $('sys-cpu-name').textContent = cpuClean || 'CPU';
    $('sys-cpu-threads').textContent = sd.threads ? `${sd.threads}` : '--';
    $('sys-cpu-load').textContent = cpuPct > 75 ? 'carga alta' : cpuPct > 35 ? 'carga media' : 'reposo óptimo';

    // RAM bar
    const ramU = Number(state.ramUsedGb || 0);
    const ramT = Number(state.ramTotalGb || 32);
    const ramP = Math.max(0, Math.min(100, state.ramPct || 0));
    $('sys-ram-txt').textContent = `${ramU.toFixed(1)} / ${ramT.toFixed(0)} GB`;
    $('sys-ram-fill').style.width = `${ramP.toFixed(1)}%`;

    // GPU Ring
    const gpuPct = state.gpu != null ? Math.max(0, Math.min(100, Math.round(state.gpu))) : (gpu.util != null ? Math.round(gpu.util) : null);
    $('sys-gpu-ring').style.strokeDashoffset = (C * (1 - (gpuPct ?? 0) / 100)).toFixed(2);
    $('sys-gpu-pct').textContent = gpuPct != null ? `${gpuPct}%` : '--%';
    $('sys-gpu-name').textContent = gpu.name || 'NVIDIA GPU';
    $('sys-gpu-temp').textContent = gpu.temp != null ? `${Math.round(gpu.temp)}°C` : '--°C';

    // VRAM bar
    const vU = gpu.vramUsed != null ? Number(gpu.vramUsed) : (gpu.usedGb != null ? Number(gpu.usedGb) : null);
    const vT = gpu.vramTotal != null ? Number(gpu.vramTotal) : (gpu.totalGb != null ? Number(gpu.totalGb) : null);
    if (vU != null && vT != null && vT > 0) {
      $('sys-vram-txt').textContent = `${vU.toFixed(1)} / ${vT.toFixed(0)} GB`;
      $('sys-vram-fill').style.width = `${Math.min(100, (vU / vT) * 100).toFixed(1)}%`;
    } else {
      $('sys-vram-txt').textContent = '-- / -- GB';
      $('sys-vram-fill').style.width = '0%';
    }

    // Disks
    const disks = Array.isArray(sd.disks) ? sd.disks : [];
    const dCard = $('sys-disks-card');
    if (disks.length) {
      dCard.classList.remove('hidden');
      const dSig = JSON.stringify(disks);
      if (dCard.dataset.sig !== dSig) {
        dCard.dataset.sig = dSig;
        dCard.innerHTML = disks.map((d) => {
          const used = Number(d.used || 0);
          const tot = Math.max(1, Number(d.total || 1));
          const pct = Math.min(100, (used / tot) * 100);
          const col = pct > 88 ? 'var(--red)' : pct > 72 ? 'var(--orange)' : 'var(--gold)';
          return `
            <div class="disk-row">
              <span class="disk-name">${escHtml(d.name)}</span>
              <div class="oled-bar"><div class="oled-bar-fill" style="width:${pct.toFixed(1)}%;background:${col}"></div></div>
              <span class="disk-txt">${used.toFixed(0)} / ${tot.toFixed(0)} GB</span>
            </div>
          `;
        }).join('');
      }
    } else {
      dCard.classList.add('hidden');
    }
  }

  function renderProcs(list) {
    procsList = Array.isArray(list) ? list : [];
    const box = $('sys-proc-list');
    const sig = procsList.map((p) => `${p.pid}:${Math.round((p.cpu ?? 0) * 10)}:${Math.round(p.mem_mb ?? p.mem ?? 0)}`).join('|');
    if (box.dataset.sig === sig) return;
    box.dataset.sig = sig;
    box.innerHTML = '';
    procsList.slice(0, 8).forEach((p) => {
      const memVal = Math.round(p.mem_mb != null ? p.mem_mb : (p.mem != null ? p.mem : 0));
      const cpuTxt = p.cpu != null ? `${Number(p.cpu).toFixed(1)}%` : (p.count > 1 ? `${p.count}×` : '—');
      const row = document.createElement('div');
      row.className = 'proc-row';
      row.innerHTML = `
        <span class="proc-name">${escHtml(p.name)}</span>
        <span class="proc-num">${cpuTxt}</span>
        <span class="proc-num">${memVal} MB</span>
        <button class="proc-kill" title="Finalizar PID ${p.pid}">×</button>
      `;
      row.querySelector('.proc-kill').addEventListener('click', () => send('killPid', { pid: p.pid }));
      box.appendChild(row);
    });
  }

  function renderAudio() {
    const src = audioDetail || (state && state.audio);
    if (!src) return;

    $('aud-dev-name').textContent = src.device || 'Salida predeterminada';
    const vol = Math.round(src.volume ?? 0);
    const muted = !!src.muted;
    const muteBtn = $('aud-mute-btn');
    muteBtn.className = `aud-circle-ic ${muted ? 'muted' : 'active'}`;
    const pctEl = $('aud-master-pct');
    pctEl.textContent = muted ? 'Silenciado' : `${vol}%`;
    pctEl.classList.toggle('muted', muted);

    const mSlider = $('aud-master-slider');
    mSlider.classList.toggle('muted', muted);
    if (!draggingMaster) setSliderVisual(mSlider, vol);

    // Output Device Selector Pills
    const devs = Array.isArray(src.devices) ? src.devices : [];
    const dBox = $('aud-devices-pills');
    const dSig = devs.map((d) => `${d.id}:${d.active ? 1 : 0}`).join('|');
    if (dBox.dataset.sig !== dSig) {
      dBox.dataset.sig = dSig;
      dBox.innerHTML = '';
      devs.forEach((d) => {
        const b = document.createElement('button');
        b.className = `dev-pill${d.active ? ' active' : ''}`;
        b.textContent = d.name;
        b.title = d.name;
        b.addEventListener('click', () => send('setAudioDevice', { id: d.id }));
        dBox.appendChild(b);
      });
    }

    // Per-App Sessions Mixer
    const sess = (audioDetail && Array.isArray(audioDetail.sessions)) ? audioDetail.sessions : [];
    const sBox = $('aud-sessions');
    const sSig = sess.map((s) => `${s.pid}:${s.name}:${s.muted ? 1 : 0}`).join('|');
    if (sBox.dataset.sig !== sSig) {
      sBox.dataset.sig = sSig;
      sBox.innerHTML = '';
      if (!sess.length) {
        sBox.innerHTML = '<div class="todo-empty" style="padding:14px">No hay aplicaciones reproduciendo audio</div>';
      } else {
        sess.forEach((s) => {
          const row = document.createElement('div');
          row.className = 'sess-row';
          row.dataset.pid = String(s.pid);

          const icBtn = document.createElement('button');
          icBtn.className = `sess-ic-btn${s.muted ? ' muted' : ''}`;
          icBtn.title = 'Silenciar / Activar';
          if (s.icon) {
            const im = document.createElement('img');
            im.src = s.icon;
            icBtn.appendChild(im);
          } else {
            icBtn.innerHTML = '<svg class="ic-xs" viewBox="0 0 24 24"><path d="M11 5L6 9H3v6h3l5 4V5z"/></svg>';
          }
          icBtn.addEventListener('click', () => send('toggleSessionMute', { pid: s.pid }));

          const col = document.createElement('div');
          col.className = 'aud-slider-col';
          col.innerHTML = `
            <div class="aud-slider-head">
              <span class="aud-name">${escHtml(s.name)}</span>
              <span class="aud-pct${s.muted ? ' muted' : ''}">${s.muted ? 'Silenciado' : `${s.volume}%`}</span>
            </div>
            <div class="oled-range${s.muted ? ' muted' : ''}" data-value="${s.volume}">
              <div class="oled-range-track"><div class="oled-range-fill"></div></div>
            </div>
          `;
          const rangeEl = col.querySelector('.oled-range');
          const valEl = col.querySelector('.aud-pct');
          setSliderVisual(rangeEl, s.volume);
          bindRangeSlider(
            rangeEl,
            (pct) => {
              draggingSessions.add(s.pid);
              valEl.textContent = `${pct}%`;
              valEl.classList.remove('muted');
              rangeEl.classList.remove('muted');
              send('setSessionVol', { pid: s.pid, percent: pct });
            },
            () => {
              setTimeout(() => draggingSessions.delete(s.pid), 180);
            }
          );

          row.appendChild(icBtn);
          row.appendChild(col);
          sBox.appendChild(row);
        });
      }
    } else {
      // Smoothly update values for existing sessions without destroying pointer capture
      sess.forEach((s) => {
        if (draggingSessions.has(s.pid)) return;
        const row = sBox.querySelector(`.sess-row[data-pid="${s.pid}"]`);
        if (!row) return;
        const rangeEl = row.querySelector('.oled-range');
        const valEl = row.querySelector('.aud-pct');
        if (rangeEl) setSliderVisual(rangeEl, s.volume);
        if (valEl) valEl.textContent = s.muted ? 'Silenciado' : `${s.volume}%`;
      });
    }

    // Bottom mini media player in Audio tab
    if (state && state.media) {
      const m = state.media;
      $('aud-media-title').textContent = m.title || 'Sin reproducción';
      $('aud-media-artist').textContent = m.artist || 'Multimedia inactiva';
      const aImg = $('aud-art');
      const aPh = $('aud-art-ph');
      if (m.thumb) {
        aImg.src = m.thumb;
        aImg.classList.remove('hidden');
        aPh.classList.add('hidden');
      } else {
        aImg.classList.add('hidden');
        aPh.classList.remove('hidden');
      }
    }
  }

  function renderNetwork() {
    if (!state) return;
    const sd = state.sysDetail || {};
    $('net-iface').textContent = sd.iface || 'Ethernet';
    const link = sd.linkMbps ? (sd.linkMbps >= 1000 ? `${(sd.linkMbps / 1000).toFixed(1)} Gb/s` : `${sd.linkMbps} Mb/s`) : '';
    $('net-sub').textContent = [sd.ip || 'Conectado', link].filter(Boolean).join(' · ');
    $('net-rx-val').textContent = `↓ ${state.netRx || '0 KB/s'}`;
    $('net-tx-val').textContent = `↑ ${state.netTx || '0 KB/s'}`;
    $('net-gaming-toggle').checked = !!state.gamingMode;
    $('net-autostart-toggle').checked = !!state.autostart;
  }

  function trayDisplayName(t) {
    const raw = (t.tip || t.tooltip || t.name || '').trim();
    if (raw) {
      const firstLine = raw.split(/\r?\n/)[0].trim();
      if (firstLine) return firstLine;
    }
    const exe = (t.exe || '').trim();
    if (exe) {
      return exe.replace(/\.exe$/i, '');
    }
    return 'Aplicación';
  }

  function renderTrayDrawer() {
    if (!state) return;
    const items = state.tray || [];
    const pins = new Set(state.trayPinned || []);
    const box = $('tray-drawer-list');
    const sig = items.map((t) => `${t.key}:${pins.has(t.key) ? 1 : 0}:${trayDisplayName(t)}:${t.icon || ''}`).join('|');
    if (box.dataset.sig === sig) return;
    box.dataset.sig = sig;
    box.innerHTML = '';
    if (!items.length) {
      box.innerHTML = '<div class="todo-empty">Sin iconos en segundo plano</div>';
      return;
    }
    items.forEach((t) => {
      const isPin = pins.has(t.key);
      const label = trayDisplayName(t);
      const row = document.createElement('div');
      row.className = 'tray-row';
      row.innerHTML = `
        ${t.icon ? `<img src="${t.icon}" alt="">` : ''}
        <span class="tray-row-name" title="${escHtml(t.tip || label)}">${escHtml(label)}</span>
        <button class="tray-pin-btn${isPin ? ' pinned' : ''}">${isPin ? 'Fijado' : 'Fijar'}</button>
      `;
      row.querySelector('.tray-row-name').addEventListener('click', (e) => {
        send('trayClick', { key: t.key, button: 'left', tip: label, x: e.clientX });
        closeAll();
      });
      row.querySelector('.tray-row-name').addEventListener('contextmenu', (e) => {
        e.preventDefault();
        send('trayClick', { key: t.key, button: 'right', tip: label, x: e.clientX });
        closeAll();
      });
      const pinBtn = row.querySelector('.tray-pin-btn');
      pinBtn.addEventListener('pointerdown', (e) => {
        e.preventDefault();
        e.stopPropagation();
        // Immediate optimistic UI feedback so clicks NEVER feel laggy or missed
        const nowPinned = !pinBtn.classList.contains('pinned');
        pinBtn.classList.toggle('pinned', nowPinned);
        pinBtn.textContent = nowPinned ? 'Fijado' : 'Fijar';
        if (state) {
          const cur = new Set(state.trayPinned || []);
          if (nowPinned) cur.add(t.key);
          else cur.delete(t.key);
          state.trayPinned = Array.from(cur);
        }
        send('toggleTrayPin', { key: t.key });
      });
      box.appendChild(row);
    });
  }

  function renderPower() {
    if (!state) return;
    const u = state.userName || 'akita';
    $('p-user').textContent = u;
    $('p-avatar').textContent = u.slice(0, 1).toUpperCase();
    const sd = state.sysDetail || {};
    const up = $('p-uptime');
    if (up) up.textContent = sd.uptime ? `Windows 11 · ${fmtUptime(sd.uptime)}` : 'Windows 11 · Mado';
  }

  // ==================== DEEP SEARCH SPOTLIGHT ====================
  function requestSearch(q) {
    searchSeq += 1;
    send('searchQuery', { q, seq: searchSeq });
  }

  function renderSearchResults(payload) {
    if (!payload || payload.seq < searchSeq) return;
    searchItems = Array.isArray(payload.items) ? payload.items : [];
    searchIdx = Math.min(searchIdx, Math.max(0, searchItems.length - 1));
    const box = $('search-results');

    if (!searchItems.length) {
      box.innerHTML = '<div class="sr-empty">Sin resultados para esta búsqueda</div>';
      syncShapeNow();
      return;
    }
    box.innerHTML = '';
    const sectionTitles = {
      calc: 'Calculadora',
      apps: 'Aplicaciones',
      files: 'Archivos y carpetas',
      actions: 'Acciones rápidas',
    };
    let lastSec = '';
    searchItems.forEach((it, idx) => {
      const sec = it.kind === 'calc' ? 'calc' : (it.section || (it.kind === 'app' ? 'apps' : it.kind === 'action' ? 'actions' : 'files'));
      if (sec !== lastSec) {
        lastSec = sec;
        const hdr = document.createElement('div');
        hdr.className = 'sr-section';
        hdr.textContent = sectionTitles[sec] || sec;
        box.appendChild(hdr);
      }
      const row = document.createElement('div');
      row.className = `sr-item${idx === searchIdx ? ' selected' : ''}`;
      const icHtml = it.icon
        ? `<img src="${it.icon}" class="${(it.isThumb || it.badge === 'JUEGO') ? 'thumb' : ''}" alt="">`
        : it.kind === 'folder'
          ? '<svg class="ic" viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg>'
          : it.kind === 'calc'
            ? '<svg class="ic" viewBox="0 0 24 24"><rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 7h8M8 12h2M14 12h2M8 16h2M14 16h2"/></svg>'
            : it.kind === 'action'
              ? '<svg class="ic" viewBox="0 0 24 24"><path d="M13 2L3 14h7l-1 8 10-12h-7l1-8z"/></svg>'
              : '<svg class="ic" viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>';

      row.innerHTML = `
        <div class="sr-ic">${icHtml}</div>
        <div class="sr-meta">
          <div class="sr-name">${escHtml(it.name)}</div>
          <div class="sr-sub">${escHtml(it.sub || '')}</div>
        </div>
        <span class="sr-badge">${escHtml(it.badge || '')}</span>
      `;
      row.addEventListener('mouseenter', () => {
        searchIdx = idx;
        highlightSearchRow();
      });
      row.addEventListener('click', (e) => {
        launchSearchItem(it, e.ctrlKey);
      });
      box.appendChild(row);
    });
    syncShapeNow(true);
  }

  function highlightSearchRow() {
    const rows = $('search-results').querySelectorAll('.sr-item');
    rows.forEach((r, i) => {
      const sel = i === searchIdx;
      r.classList.toggle('selected', sel);
      if (sel) r.scrollIntoView({ block: 'nearest' });
    });
  }

  function launchSearchItem(it, reveal) {
    if (!it) return;
    if (reveal && (it.kind === 'file' || it.kind === 'folder')) {
      send('searchReveal', { path: it.target });
    } else {
      send('searchOpen', { target: it.target, key: it.key, kind: it.kind });
    }
    closeAll();
  }

  function renderSearchStats() {
    if (!state || !state.searchCounts) return;
    const { apps, files } = state.searchCounts;
    $('search-stats').textContent = files > 0
      ? `Indexados: ${files.toLocaleString('es-ES')} archivos · ${apps} apps`
      : `Indexando archivos... (${apps} apps listas)`;
  }

  function showToast(title, sub) {
    $('toast-title').textContent = title || 'Mado';
    $('toast-sub').textContent = sub || '';
    $('toast').classList.remove('hidden');
    syncShapeNow();
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      $('toast').classList.add('hidden');
      syncShapeNow();
    }, 2400);
  }

  // Block Chromium/WebView2 default browser context menu everywhere!
  document.addEventListener('contextmenu', (e) => e.preventDefault());

  // Right-click Audio icon on bar -> instant SoundSwitch output cycle
  $('btn-audio').addEventListener('contextmenu', (e) => { e.preventDefault(); send('soundSwitch'); });

  // ==================== EVENT WIRING ====================
  $('btn-start').addEventListener('click', () => { closeAll(); send('openWinStart'); });
  $('btn-start').addEventListener('contextmenu', (e) => { e.preventDefault(); closeAll(); send('openWinX'); });
  $('mado-search-btn').addEventListener('click', () => openSearch());
  $('mado-wallpaper-btn').addEventListener('click', () => send('nextWallpaper'));
  $('logo-opt-mado').addEventListener('click', () => send('setLogoStyle', { style: 'mado' }));
  $('logo-opt-akita').addEventListener('click', () => send('setLogoStyle', { style: 'akita' }));
  const thIslands = $('theme-opt-islands');
  const thNotch = $('theme-opt-notch');
  if (thIslands) thIslands.addEventListener('click', () => send('setLayoutTheme', { theme: 'islands' }));
  if (thNotch) thNotch.addEventListener('click', () => send('setLayoutTheme', { theme: 'notch' }));

  document.querySelectorAll('[data-hub]').forEach((btn) => {
    btn.addEventListener('click', () => openHub(btn.dataset.hub));
  });
  document.querySelectorAll('.hub-tab').forEach((tab) => {
    tab.addEventListener('click', () => openHub(tab.dataset.hubTab));
  });

  $('btn-tray').addEventListener('click', () => openCompact('tray', $('btn-tray')));
  $('btn-power').addEventListener('click', () => openCompact('power', $('btn-power')));

  // Media buttons (Resumen + Audio mini)
  $('m-prev').addEventListener('click', () => send('mediaPrev'));
  $('m-play').addEventListener('click', () => send('mediaPlayPause'));
  $('m-next').addEventListener('click', () => send('mediaNext'));
  $('am-prev').addEventListener('click', () => send('mediaPrev'));
  $('am-play').addEventListener('click', () => send('mediaPlayPause'));
  $('am-next').addEventListener('click', () => send('mediaNext'));

  function setCalLarge(next) {
    calLarge = Boolean(next);
    const grid = document.querySelector('.resumen-grid');
    if (grid) {
      if (calLarge && todosLarge) {
        todosLarge = false;
        grid.classList.remove('todos-large');
        const tBtn = $('todo-expand-btn');
        if (tBtn) tBtn.textContent = '⤢';
        $('todo-input').rows = 1;
        $('todo-input').placeholder = 'Nuevo recordatorio...';
      }
      grid.classList.toggle('cal-large', calLarge);
    }
    const btn = $('cal-today');
    if (btn) {
      btn.classList.toggle('active', calLarge);
      btn.title = calLarge ? 'Volver a vista compacta' : 'Expandir varios meses';
    }
    renderCalendar();
    syncHubHeight(true);
  }

  // Calendar nav
  $('cal-prev').addEventListener('click', () => {
    calDate.setMonth(calDate.getMonth() - (calLarge ? 6 : 1));
    renderCalendar();
  });
  $('cal-next').addEventListener('click', () => {
    calDate.setMonth(calDate.getMonth() + (calLarge ? 6 : 1));
    renderCalendar();
  });
  $('cal-today').addEventListener('click', () => setCalLarge(!calLarge));
  $('cal-jump-today').addEventListener('click', () => {
    calDate = new Date();
    selectedDayKey = '';
    $('todo-date').value = '';
    renderCalendar();
    renderTodos(state && state.todos);
    syncHubHeight(true);
  });
  $('cal-multi-open-day').addEventListener('click', () => {
    setCalLarge(false);
    renderTodos(state && state.todos);
  });
  // Mouse wheel scrolling on expanded multi-month calendar (steps 1 row = 3 months per tick)
  const calCard = document.querySelector('.resumen-cal');
  if (calCard) {
    let calWheelAt = 0;
    calCard.addEventListener('wheel', (e) => {
      if (!calLarge) return;
      e.preventDefault();
      const now = Date.now();
      if (now - calWheelAt < 130) return;
      const dy = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
      if (Math.abs(dy) < 4) return;
      calWheelAt = now;
      calDate.setMonth(calDate.getMonth() + (dy > 0 ? 3 : -3));
      renderCalendar();
    }, { passive: false });
  }
  $('todo-clear-due').addEventListener('click', () => { selectedDayKey = ''; $('todo-date').value = ''; $('todo-time').value = ''; renderCalendar(); renderTodos(state && state.todos); });
  $('todo-filter-all').addEventListener('click', () => { selectedDayKey = ''; $('todo-date').value = ''; renderCalendar(); renderTodos(state && state.todos); });
  $('todo-date').addEventListener('change', (e) => { selectedDayKey = e.target.value || ''; renderCalendar(); renderTodos(state && state.todos); });
  $('todo-time').addEventListener('change', updateDuePickerChip);

  // Expand / collapse Large Reminders mode
  $('todo-expand-btn').addEventListener('click', () => {
    if (calLarge) setCalLarge(false);
    todosLarge = !todosLarge;
    const grid = document.querySelector('.resumen-grid');
    if (grid) grid.classList.toggle('todos-large', todosLarge);
    const btn = $('todo-expand-btn');
    btn.textContent = todosLarge ? '⤡' : '⤢';
    $('todo-input').rows = todosLarge ? 3 : 1;
    $('todo-input').placeholder = todosLarge
      ? 'Escribe tu recordatorio completo aquí... (Enter para guardar, Shift+Enter salto de línea)'
      : 'Nuevo recordatorio...';
    syncHubHeight(true);
    if (todosLarge) {
      send('setFocus', { focus: true });
      requestAnimationFrame(() => $('todo-input').focus());
    }
  });

  // Enter submits reminder (Shift+Enter inserts newline in Large mode!)
  $('todo-input').addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      $('todo-form').requestSubmit();
    }
  });

  // Ensure Win32 focus is active when clicking reminder inputs without stealing DOM focus
  ['todo-input', 'todo-date', 'todo-time'].forEach((id) => {
    $(id).addEventListener('pointerdown', () => send('setFocus', { focus: true }));
  });
  $('todo-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const inp = $('todo-input');
    const txt = inp.value.trim();
    if (!txt) return;
    const dVal = $('todo-date').value || selectedDayKey;
    const tVal = $('todo-time').value || '09:00';
    let due = '';
    if (dVal) {
      due = `${dVal}T${tVal.slice(0, 5)}`;
    } else if ($('todo-time').value) {
      const now = new Date();
      due = `${dateKey(now.getFullYear(), now.getMonth(), now.getDate())}T${tVal.slice(0, 5)}`;
    }
    inp.value = '';
    $('todo-time').value = '';
    send('todoAdd', { text: txt, due });
  });

  // AI & Local AI controls (explicit start/stop + busy lock to prevent double-toggle bounce)
  let laiActionBusy = false;
  let laiPendingAction = '';
  let laiBusyTimer = null;
  function triggerLocalAiAction(action) {
    if (laiActionBusy) return;
    laiActionBusy = true;
    laiPendingAction = action;
    renderLocalAi();
    send('localAiToggle', { action });
    clearTimeout(laiBusyTimer);
    laiBusyTimer = setTimeout(() => {
      laiActionBusy = false;
      laiPendingAction = '';
      renderLocalAi();
    }, 1800);
  }
  $('lai-master-toggle').addEventListener('change', (e) => {
    triggerLocalAiAction(e.target.checked ? 'start' : 'stop');
  });
  $('lai-action-btn').addEventListener('click', () => {
    const st = state && state.localAi && state.localAi.state;
    const isOn = st === 'loaded' || st === 'loading';
    triggerLocalAiAction(isOn ? 'stop' : 'start');
  });
  $('lai-copy-btn').addEventListener('click', () => {
    const url = (state && state.localAi && state.localAi.apiUrl) || `http://${$('lai-api-url').textContent}`;
    send('copyText', { text: url, label: 'API copiada' });
  });

  // System buttons
  $('btn-taskmgr').addEventListener('click', () => { send('openTaskmgr'); closeAll(); });
  $('btn-resmon').addEventListener('click', () => { send('openResmon'); closeAll(); });

  // Audio master controls
  $('aud-mute-btn').addEventListener('click', () => send('toggleMute'));
  $('aud-switch-btn').addEventListener('click', () => send('soundSwitch'));
  bindRangeSlider(
    $('aud-master-slider'),
    (pct) => {
      draggingMaster = true;
      $('aud-master-pct').textContent = `${pct}%`;
      $('aud-master-pct').classList.remove('muted');
      $('aud-master-slider').classList.remove('muted');
      $('bar-vol-val').textContent = `${pct}`;
      send('setMasterVol', { percent: pct });
    },
    () => {
      setTimeout(() => { draggingMaster = false; }, 180);
    }
  );

  // Network quick settings & toggles
  document.querySelectorAll('.net-action-card').forEach((b) => {
    b.addEventListener('click', () => { send('openUri', { uri: b.dataset.uri }); closeAll(); });
  });
  $('net-gaming-toggle').addEventListener('change', () => send('toggleGamingMode'));
  $('net-autostart-toggle').addEventListener('change', () => send('toggleAutostart'));

  // Power actions
  document.querySelectorAll('[data-pwr]').forEach((b) => {
    b.addEventListener('click', () => { send('power', { action: b.dataset.pwr }); closeAll(); });
  });
  $('pwr-settings').addEventListener('click', () => { send('openSettings'); closeAll(); });

  // App context menu
  document.querySelectorAll('#app-ctx .ctx-item').forEach((b) => {
    b.addEventListener('click', () => {
      if (!ctxApp) return;
      const a = b.dataset.act;
      if (a === 'focus') send('appFocus', { hwnd: ctxApp.hwnd });
      else if (a === 'new') send('appLaunch', { path: ctxApp.path });
      else if (a === 'folder') send('appOpenFolder', { path: ctxApp.path });
      else if (a === 'close') send('appClose', { hwnd: ctxApp.hwnd });
      else if (a === 'kill') send('appKill', { hwnd: ctxApp.hwnd, pid: ctxApp.pid });
      closeAll();
    });
  });

  // Search keyboard navigation
  $('search-input').addEventListener('input', (e) => {
    searchIdx = 0;
    requestSearch(e.target.value);
  });
  $('search-input').addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (searchItems.length) {
        searchIdx = (searchIdx + 1) % searchItems.length;
        highlightSearchRow();
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (searchItems.length) {
        searchIdx = (searchIdx - 1 + searchItems.length) % searchItems.length;
        highlightSearchRow();
      }
    } else if (e.key === 'Enter') {
      e.preventDefault();
      launchSearchItem(searchItems[searchIdx], e.ctrlKey);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      closeAll();
    }
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && activeSurface) {
      closeAll();
    }
  });

  // ==================== RUST -> JS BRIDGE ====================
  window.__smoothEmit = (ch, data) => {
    if (ch === 'state') {
      state = data;
      renderBar();
      renderSearchStats();
      renderTrayDrawer();
      renderPower();
      if (activeSurface === 'hub:resumen') { renderResumen(); renderCalendar(); }
      else if (activeSurface === 'hub:ai') renderAiQuotas();
      else if (activeSurface === 'hub:localai') renderLocalAi();
      else if (activeSurface === 'hub:system') renderSystem();
      else if (activeSurface === 'hub:audio') renderAudio();
      else if (activeSurface === 'hub:network' || activeSurface === 'hub:mado') renderNetwork();
      checkDueReminders(state.todos);
    } else if (ch === 'audioDetail') {
      audioDetail = data;
      if (activeSurface === 'hub:audio') renderAudio();
    } else if (ch === 'todos') {
      if (state) state.todos = data;
      renderTodos(data);
      renderCalendar();
    } else if (ch === 'searchResults') {
      renderSearchResults(data);
    } else if (ch === 'openSearch') {
      openSearch(data);
    } else if (ch === 'toggleHubTab') {
      openHub((data && data.tab) || 'localai');
      if (data && data.focusTodo && activeSurface === 'hub:resumen') {
        send('setFocus', { focus: true });
        const focusTodoInput = () => {
          const inp = $('todo-input');
          if (inp && activeSurface === 'hub:resumen') inp.focus();
        };
        requestAnimationFrame(focusTodoInput);
        setTimeout(focusTodoInput, 90);
      }
    } else if (ch === 'closePopovers') {
      closeAll(false, true);
    } else if (ch === 'toast') {
      showToast(data.title, data.sub);
    }
  };

  const barOcLogo = $('bar-oc-logo');
  if (barOcLogo) barOcLogo.src = OPENCODE_LOGO_PNG;
  const barCodexLogo = $('bar-codex-logo');
  if (barCodexLogo) barCodexLogo.src = CODEX_LOGO_PNG;

  renderCalendar();
  if (typeof ResizeObserver !== 'undefined') {
    const ro = new ResizeObserver((entries) => {
      let innerChanged = false;
      for (const e of entries) {
        if (e.target && e.target.id === 'hub-inner') innerChanged = true;
      }
      if (innerChanged) {
        syncHubHeight(false);
      } else {
        clearTimeout(roTimer);
        roTimer = setTimeout(() => syncShapeNow(), 45);
      }
    });
    document.querySelectorAll('.shape-box:not(#hub-drawer)').forEach((el) => ro.observe(el));
    const hubInner = $('hub-inner');
    if (hubInner) ro.observe(hubInner);
  }
  send('ready');
  scheduleShapeSync();
  window.addEventListener('resize', scheduleShapeSync);
})();
