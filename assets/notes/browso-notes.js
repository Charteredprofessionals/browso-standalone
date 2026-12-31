/* Browso Notes Bridge — 5-Theme Sync + Silent Native Rust Persistence for offidia */
(function () {
  "use strict";

  const params = new URLSearchParams(window.location.search);
  const nbId = params.get("nb") || "";
  const nbTitle = params.get("title") || "Browso Notes";

  // --- 1. Live 5-Theme + Accent Sync (Light, Sepia, Nordic, Dark, Oled) ---
  function hexToRgba(hex, alpha) {
    const clean = (hex || "").replace("#", "").trim();
    if (clean.length !== 6) return `rgba(35,131,226,${alpha})`;
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha})`;
  }

  function ensureThemeStyle() {
    let st = document.getElementById("browso-theme-override");
    if (!st) {
      st = document.createElement("style");
      st.id = "browso-theme-override";
      document.head.appendChild(st);
    }
    return st;
  }

  const PRESETS = {
    light:  { dark: false, bg: "#ffffff", side: "#f5f5f7", fg: "#1d1d1f", muted: "#6e6e73", line: "#e5e5e7", code: "#f2f2f7", callout: "#f5f5f7", accent: "#0071e3" },
    sepia:  { dark: false, bg: "#f7f1e3", side: "#efe6d1", fg: "#3d3124", muted: "#756654", line: "#dfd3b8", code: "#ede3cc", callout: "#eee4cd", accent: "#9e5c22" },
    nordic: { dark: true,  bg: "#2e3440", side: "#242933", fg: "#eceff4", muted: "#a5b1c2", line: "#3b4252", code: "#343b49", callout: "#343b49", accent: "#88c0d0" },
    dark:   { dark: true,  bg: "#161b26", side: "#10141d", fg: "#e6edf3", muted: "#9aa5b1", line: "#262f42", code: "#1d2433", callout: "#1e2536", accent: "#4f8cff" },
    black:  { dark: true,  bg: "#000000", side: "#0a0a0c", fg: "#f2f2f7", muted: "#8e8e93", line: "#1f1f24", code: "#111115", callout: "#121216", accent: "#0a84ff" },
  };

  window.browsoApplyTheme = function (theme, palette) {
    const base = PRESETS[theme] || PRESETS.dark;
    const isDark = palette && typeof palette.dark === "boolean" ? palette.dark : base.dark;
    const bg = (palette && palette.page) || base.bg;
    const side = (palette && palette.bar) || base.side;
    const fg = (palette && palette.text) || base.fg;
    const muted = (palette && palette.dim) || base.muted;
    const code = (palette && palette.field) || base.code;
    const accent = (palette && palette.accent) || base.accent;
    const hover = isDark ? "rgba(255,255,255,0.07)" : "rgba(29,29,31,0.06)";
    const press = isDark ? "rgba(255,255,255,0.13)" : "rgba(29,29,31,0.12)";
    const line = isDark ? "rgba(255,255,255,0.10)" : "rgba(29,29,31,0.12)";
    const faint = hexToRgba(fg, 0.42);
    const sel = hexToRgba(accent, isDark ? 0.28 : 0.18);
    const csel = hexToRgba(accent, isDark ? 0.14 : 0.08);
    const thumb = isDark ? "rgba(255,255,255,0.22)" : "rgba(29,29,31,0.22)";
    const thumbHover = isDark ? "rgba(255,255,255,0.38)" : "rgba(29,29,31,0.38)";
    const shadow = isDark
      ? "0 0 0 1px rgba(255,255,255,0.09), 0 4px 10px rgba(0,0,0,0.35), 0 12px 30px rgba(0,0,0,0.5)"
      : "0 0 0 1px rgba(15,15,15,0.06), 0 3px 8px rgba(15,15,15,0.09), 0 9px 24px rgba(15,15,15,0.16)";

    ensureThemeStyle().textContent = `
      :root, html, body {
        --bg: ${bg} !important;
        --side: ${side} !important;
        --fg: ${fg} !important;
        --muted: ${muted} !important;
        --faint: ${faint} !important;
        --line: ${line} !important;
        --hover: ${hover} !important;
        --press: ${press} !important;
        --accent: ${accent} !important;
        --sel: ${sel} !important;
        --csel: ${csel} !important;
        --code-bg: ${code} !important;
        --callout: ${code} !important;
        --scroll-thumb: ${thumb} !important;
        --scroll-thumb-hover: ${thumbHover} !important;
        --shadow: ${shadow} !important;
        color-scheme: ${isDark ? "dark" : "light"} !important;
      }
      .upd-badge { display: none !important; }
    `;
  };

  // Apply initial theme immediately from query params
  window.browsoApplyTheme(params.get("theme") || "dark", {
    accent: params.get("accent") ? "#" + params.get("accent").replace("#", "") : undefined,
    accentHover: params.get("accentHover") ? "#" + params.get("accentHover").replace("#", "") : undefined,
  });

  // --- 2. Silent Native Rust Persistence Bridge ---
  const hasWebView = !!(window.chrome && window.chrome.webview && window.chrome.webview.postMessage);
  let lastSavedRev = -1;
  let lastSavedJson = "";
  let saveTimer = null;
  let loadedFromHost = false;

  function postMsg(obj) {
    if (!hasWebView) return;
    try {
      window.chrome.webview.postMessage(obj);
    } catch (_) {}
  }

  function currentDocPayload() {
    if (!window.offidia) return null;
    try {
      const doc = window.offidia.doc();
      if (!doc || typeof doc !== "object") return null;
      const pages = Array.isArray(doc.pages) ? doc.pages.length : 0;
      const title = String(doc.title || nbTitle || "Notebook").trim() || "Notebook";
      return { title, pages, doc };
    } catch (_) {
      return null;
    }
  }

  function flushSave(force) {
    if (!nbId || !loadedFromHost || !window.offidia) return;
    const st = window.offidia.status ? window.offidia.status() : null;
    if (!force && st && st.rev === lastSavedRev) return;
    const p = currentDocPayload();
    if (!p) return;
    const json = JSON.stringify(p.doc);
    if (!force && json === lastSavedJson) {
      if (st) lastSavedRev = st.rev;
      return;
    }
    lastSavedJson = json;
    if (st) lastSavedRev = st.rev;
    postMsg({
      __browso_notes: "save",
      id: nbId,
      title: p.title,
      pages: p.pages,
      doc: json,
    });
  }

  function scheduleSave() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => flushSave(false), 700);
  }

  // Called by Rust after navigation completes to hydrate the notebook cleanly.
  window.__browsoNotesLoad = function (id, title, jsonStr) {
    if (!window.offidia) return false;
    if (id && nbId && id !== nbId) return false;
    try {
      const parsed = jsonStr ? JSON.parse(jsonStr) : null;
      if (parsed && typeof parsed === "object") {
        window.offidia.loadDoc(parsed);
        lastSavedJson = JSON.stringify(window.offidia.doc());
      } else {
        lastSavedJson = "";
      }
      loadedFromHost = true;
      const st = window.offidia.status ? window.offidia.status() : null;
      if (st) lastSavedRev = st.rev;
      if (title) document.title = title;
      // Attach a virtual writable handle so Edit mode + Ctrl+S work silently without picker prompts.
      let virtualMtime = Date.now();
      let cachedHtml = null;
      const vHandle = {
        kind: "file",
        name: (title || nbTitle) + ".html",
        async queryPermission() { return "granted"; },
        async requestPermission() { return "granted"; },
        async getFile() {
          if (cachedHtml === null) cachedHtml = window.offidia.serialize();
          return new File([cachedHtml], (title || nbTitle) + ".html", {
            type: "text/html;charset=utf-8",
            lastModified: virtualMtime,
          });
        },
        async createWritable() {
          const chunks = [];
          return {
            async write(data) {
              if (typeof data === "string") chunks.push(data);
              else if (data && data.data !== undefined) chunks.push(String(data.data));
              else if (data instanceof Blob) chunks.push(await data.text());
            },
            async seek() {},
            async truncate() {},
            async close() {
              if (chunks.length) cachedHtml = chunks.join("");
              else cachedHtml = window.offidia.serialize();
              virtualMtime = Date.now();
              flushSave(true);
            },
          };
        },
      };
      if (typeof window.offidia.attachHandle === "function") {
        Promise.resolve(window.offidia.attachHandle(vHandle))
          .catch(() => {})
          .finally(() => {
            try { window.offidia.setMode("edit"); } catch (_) {}
          });
      } else {
        try { window.offidia.setMode("edit"); } catch (_) {}
      }
      return true;
    } catch (_) {
      loadedFromHost = true;
      return false;
    }
  };

  // Periodic background dirty check + instant flush on Ctrl+S / hide / unload.
  setInterval(() => {
    if (!loadedFromHost || !window.offidia) return;
    try {
      const st = window.offidia.status ? window.offidia.status() : null;
      if (st && st.rev !== lastSavedRev) scheduleSave();
    } catch (_) {}
  }, 800);

  window.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "s") {
      setTimeout(() => flushSave(true), 80);
    }
  }, true);
  window.addEventListener("beforeunload", () => flushSave(true));
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") flushSave(true);
  });

  // Notify Rust host that the editor DOM + window.offidia API are ready for hydration.
  if (nbId && hasWebView) {
    postMsg({ __browso_notes: "ready", id: nbId });
  }
})();
