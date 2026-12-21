// Native Rust <-> WebView2 bridge implementing the exact `window.notch` API
// expected by `akita-notch/renderer/app.js`.
(() => {
  const listeners = new Map();
  const pending = new Map();
  let nextId = 1;

  function post(msg) {
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(JSON.stringify(msg));
    }
  }

  function invoke(ch, payload) {
    return new Promise((resolve) => {
      const id = nextId++;
      pending.set(id, resolve);
      post({ id, ch, payload: payload === undefined ? null : payload });
      setTimeout(() => {
        if (pending.has(id)) {
          pending.delete(id);
          resolve(null);
        }
      }, 10000);
    });
  }

  function send(ch, payload) {
    post({ id: 0, ch, payload: payload === undefined ? null : payload });
  }

  function on(ch) {
    return (fn) => {
      if (!listeners.has(ch)) listeners.set(ch, []);
      listeners.get(ch).push(fn);
    };
  }

  window.__notchResolve = (id, data) => {
    const fn = pending.get(id);
    if (fn) {
      pending.delete(id);
      fn(data);
    }
  };

  window.__notchEmit = (ch, data) => {
    const list = listeners.get(ch);
    if (!list) return;
    for (const fn of list) {
      try { fn(data); } catch (err) { console.error('notch listener error', ch, err); }
    }
  };

  window.notch = {
    config: () => invoke('config'),
    setPins: (pins) => invoke('set-pins', pins),
    shape: (rects) => send('shape', rects),
    hold: (h) => send('hold', h),
    focusable: (on) => send('focusable', on),
    onHover: on('hover'),
    onCollapse: on('collapse'),
    panelOpen: (open) => send('panel-open', open),
    native: (cmd) => send('native', cmd),
    onNative: on('native'),
    onExpand: on('expand'),

    // Home-dashboard tasks & stats (proxied via native Rust HTTP to avoid WebView2 CORS)
    todos: () => invoke('todos'),
    todoAdd: (payload) => invoke('todo-add', payload),
    todoUpdate: (payload) => invoke('todo-update', payload),
    todoToggle: (id) => invoke('todo-toggle', id),
    todoDelete: (id) => invoke('todo-delete', id),
    stats: () => invoke('stats'),

    barExtras: () => invoke('bar-extras'),
    openHome: () => invoke('open-home'),
    openFolder: (i) => invoke('open-folder', i),
    openUri: (u) => invoke('open-uri', u),
    wallpaperNext: () => invoke('wallpaper-next'),
    wallpaperPick: () => invoke('wallpaper-pick'),
    launch: (w) => invoke('launch', w),
    power: (a) => invoke('power', a),
    powerPlans: () => invoke('power-plans'),
    setPowerPlan: (g) => invoke('power-plan-set', g),
    themeGet: () => invoke('theme-get'),
    themeToggle: () => invoke('theme-toggle'),
    gamingModeGet: () => invoke('gaming-mode-get'),
    gamingModeToggle: () => invoke('gaming-mode-toggle'),
    onGamingMode: on('gaming-mode'),
    fileIcon: (exe) => invoke('file-icon', exe),
    contextMenu: () => send('context-menu'),
    trayClick: (key, button) => send('tray-click', { key, button }),

    aiAsk: (question, modelId) => invoke('ai-ask', { question, modelId }),
    aiAskSelect: (modelId) => invoke('ai-ask-select', modelId),
    aiAskReset: () => invoke('ai-ask-reset'),
    onAiAskChunk: on('ai-ask-chunk'),

    localAiStatus: () => invoke('local-ai-status'),
    localAiStart: (id) => invoke('local-ai-start', id),
    localAiStop: () => invoke('local-ai-stop'),
    localAiSelect: (id) => invoke('local-ai-select', id),
    localAiCopy: () => invoke('local-ai-copy'),

    onLauncher: on('launcher'),
    onAskHotkey: on('ask-hotkey'),
    onLauncherIndex: on('launcher-index'),
    launcherIndex: () => invoke('launcher-index'),
    launcherFiles: (q) => invoke('launcher-files', q),
    launcherOpen: (it) => invoke('launcher-open', it),
    launcherReveal: (p) => invoke('launcher-reveal', p),
    log: (...a) => send('log', a),
  };
})();
