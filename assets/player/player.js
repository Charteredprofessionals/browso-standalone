/* Browso Media Player — Clean, Fast, Zero-Bloat Runtime */
(function () {
  "use strict";

  const $ = (id) => document.getElementById(id);

  // --- Browser Theme & Accent Sync ---
  function applyPalette(palette) {
    if (!palette) return;
    const r = document.documentElement.style;
    if (palette.page) r.setProperty("--bg", palette.page);
    if (palette.bar) r.setProperty("--bar", palette.bar);
    if (palette.field) r.setProperty("--surface", palette.field);
    if (palette.hover) r.setProperty("--hover", palette.hover);
    if (palette.text) r.setProperty("--text", palette.text);
    if (palette.dim) r.setProperty("--muted", palette.dim);
    if (palette.accent) r.setProperty("--accent", palette.accent);
    if (palette.accentHover) r.setProperty("--accent-hover", palette.accentHover);
    if (typeof palette.dark === "boolean") {
      r.setProperty(
        "--border",
        palette.dark ? "rgba(255,255,255,0.11)" : "rgba(29,29,31,0.13)"
      );
    }
  }

  window.browsoApplyTheme = function (theme, palette) {
    if (theme && ["light", "sepia", "nordic", "dark", "black"].includes(theme)) {
      document.documentElement.setAttribute("data-theme", theme);
    }
    if (palette) applyPalette(palette);
  };

  // --- Elements ---
  const shell = $("playerShell");
  const topbar = $("topbar");
  const controls = $("controls");
  const stage = $("stage");
  const video = $("video");
  const trackTitle = $("trackTitle");
  const metaBadge = $("metaBadge");
  const audioCard = $("audioCard");
  const audioDisc = $("audioDisc");
  const audioName = $("audioName");
  const audioSub = $("audioSub");
  const subtitleBox = $("subtitleBox");
  const osd = $("osd");
  const emptyOverlay = $("emptyOverlay");
  const queueDrawer = $("queueDrawer");
  const queueList = $("queueList");
  const queueCount = $("queueCount");
  const subPopover = $("subPopover");
  const subList = $("subList");
  const subOffsetVal = $("subOffsetVal");
  const eqPopover = $("eqPopover");
  const eqBands = $("eqBands");
  const eqPreset = $("eqPreset");
  const compToggle = $("compToggle");
  const seekRow = $("seekRow");
  const seekFill = $("seekFill");
  const seekBuf = $("seekBuf");
  const seekTip = $("seekTip");
  const curTime = $("curTime");
  const totTime = $("totTime");
  const btnPlay = $("btnPlay");
  const btnMute = $("btnMute");
  const volSlider = $("volSlider");
  const volVal = $("volVal");
  const speedSelect = $("speedSelect");
  const aspectSelect = $("aspectSelect");
  const btnShuffle = $("btnShuffle");
  const btnLoop = $("btnLoop");
  const fileInput = $("fileInput");
  const folderInput = $("folderInput");
  const subInput = $("subInput");
  const streamForm = $("streamForm");
  const streamInput = $("streamInput");

  // --- State ---
  let queue = [];
  let currentIndex = -1;
  let loopMode = "off"; // off | all | one
  let autoPlay = true;
  let shuffled = false;
  let hlsInstance = null;
  let dashInstance = null;
  let subTracks = []; // { name, cues }
  let activeSubIndex = -1;
  let subOffset = 0;
  let osdTimer = null;
  let idleTimer = null;
  let controlsHovered = false;

  const AUTO_HIDE_MS = 2400;

  function overlaysOpen() {
    return queueDrawer.classList.contains("open") || !subPopover.hidden || !eqPopover.hidden;
  }

  function scheduleAutoHide() {
    clearTimeout(idleTimer);
    const active = shell.classList.contains("video-active");
    if (!active || video.paused || video.ended || !emptyOverlay.hidden || controlsHovered || overlaysOpen()) {
      shell.classList.remove("idle-playing");
      return;
    }
    idleTimer = setTimeout(() => {
      if (shell.classList.contains("video-active") && !video.paused && !video.ended && !controlsHovered && !overlaysOpen()) {
        shell.classList.add("idle-playing");
      }
    }, AUTO_HIDE_MS);
  }

  function wakeControls() {
    shell.classList.remove("idle-playing");
    scheduleAutoHide();
  }

  [topbar, controls].forEach((el) => {
    if (!el) return;
    el.addEventListener("mouseenter", () => { controlsHovered = true; wakeControls(); });
    el.addEventListener("mouseleave", () => { controlsHovered = false; scheduleAutoHide(); });
  });
  ["mousemove", "mousedown", "touchstart"].forEach((ev) => {
    shell.addEventListener(ev, wakeControls, { passive: true });
  });
  shell.addEventListener("mouseleave", () => {
    if (!controlsHovered && shell.classList.contains("video-active") && !video.paused && !video.ended && !overlaysOpen()) {
      clearTimeout(idleTimer);
      idleTimer = setTimeout(() => {
        if (!controlsHovered && !video.paused && !video.ended && !overlaysOpen()) {
          shell.classList.add("idle-playing");
        }
      }, 450);
    }
  });
  ["play", "pause", "ended", "seeking", "volumechange"].forEach((ev) => {
    video.addEventListener(ev, wakeControls);
  });

  // Web Audio Graph (lazy-created on user playback)
  const EQ_FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
  const EQ_PRESETS = {
    flat:   [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    bass:   [6, 5, 3, 1, 0, 0, 0, 1, 2, 2],
    vocal:  [-2, -1, 0, 2, 4, 4, 3, 1, 0, -1],
    cinema: [4, 3, 1, 0, -1, 1, 2, 3, 3, 2],
    night:  [-3, -2, 0, 2, 3, 3, 2, 0, -2, -3],
  };
  let audioCtx = null;
  let gainNode = null;
  let compNode = null;
  let analyserNode = null;
  let vizRaf = 0;
  let abA = null;
  let abB = null;
  let subTrPending = new Map();
  let subTrRid = 1000;
  const audioViz = document.getElementById("audioViz");
  const seekAb = document.getElementById("seekAb");
  const btnAb = document.getElementById("btnAb");
  const subTrLang = document.getElementById("subTrLang");
  const btnSubTranslate = document.getElementById("btnSubTranslate");
  let filters = [];
  let eqSliders = [];

  // --- Helpers ---
  function fmtTime(sec) {
    if (!Number.isFinite(sec) || sec < 0) return "00:00";
    const s = Math.floor(sec);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return h > 0 ? `${h}:${pad(m)}:${pad(r)}` : `${pad(m)}:${pad(r)}`;
  }

  function showOsd(msg) {
    osd.textContent = msg;
    osd.hidden = false;
    clearTimeout(osdTimer);
    osdTimer = setTimeout(() => { osd.hidden = true; }, 1400);
  }

  function isAudioName(name) {
    return /\.(mp3|flac|wav|ogg|m4a|aac|opus)$/i.test(name || "");
  }

  function isSubName(name) {
    return /\.(srt|vtt|ass|ssa)$/i.test(name || "");
  }

  function destroyStreams() {
    if (hlsInstance) {
      try { hlsInstance.destroy(); } catch (_) {}
      hlsInstance = null;
    }
    if (dashInstance) {
      try { dashInstance.reset(); } catch (_) {}
      dashInstance = null;
    }
  }

  function canAttachWebAudio(url) {
    if (!url) return false;
    if (url.startsWith("blob:") || url.startsWith("data:")) return true;
    try {
      const u = new URL(url, window.location.href);
      return u.origin === window.location.origin || u.hostname === "media.browso.local";
    } catch (_) {
      return false;
    }
  }

  function ensureAudioGraph(forceForEq = false) {
    const cur = queue[currentIndex];
    // CRITICAL: Never call createMediaElementSource() on cross-origin HTTP(S) streams automatically,
    // because Web Audio CORS tainting silences audio / breaks playback when servers omit ACAO headers.
    if (!audioCtx && !forceForEq && cur && !canAttachWebAudio(cur.url)) {
      return;
    }
    if (audioCtx) {
      if (audioCtx.state === "suspended") audioCtx.resume().catch(() => {});
      return;
    }
    const Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return;
    try {
      audioCtx = new Ctx();
      const src = audioCtx.createMediaElementSource(video);
      gainNode = audioCtx.createGain();
      gainNode.gain.value = (Number(volSlider.value) || 100) / 100;
      compNode = audioCtx.createDynamicsCompressor();
      compNode.threshold.value = compToggle.checked ? -24 : 0;
      compNode.ratio.value = compToggle.checked ? 12 : 1;
      analyserNode = audioCtx.createAnalyser();
      analyserNode.fftSize = 64;
      analyserNode.smoothingTimeConstant = 0.78;

      filters = EQ_FREQS.map((freq, idx) => {
        const f = audioCtx.createBiquadFilter();
        f.type = idx === 0 ? "lowshelf" : idx === EQ_FREQS.length - 1 ? "highshelf" : "peaking";
        f.frequency.value = freq;
        f.Q.value = 1;
        f.gain.value = eqSliders[idx] ? Number(eqSliders[idx].value) || 0 : 0;
        return f;
      });

      let node = src;
      for (const f of filters) { node.connect(f); node = f; }
      node.connect(compNode);
      compNode.connect(gainNode);
      gainNode.connect(analyserNode);
      analyserNode.connect(audioCtx.destination);
      startVisualizer();
    } catch (_) {
      audioCtx = null;
    }
  }

  function startVisualizer() {
    if (!audioViz || !analyserNode || vizRaf) return;
    const ctx2d = audioViz.getContext("2d");
    const bins = new Uint8Array(analyserNode.frequencyBinCount);
    const draw = () => {
      if (!analyserNode) { vizRaf = 0; return; }
      vizRaf = requestAnimationFrame(draw);
      if (audioCard.hidden) return;
      const w = audioViz.width, h = audioViz.height;
      ctx2d.clearRect(0, 0, w, h);
      analyserNode.getByteFrequencyData(bins);
      const count = 24;
      const step = Math.max(1, Math.floor(bins.length / count));
      const gap = 3;
      const bw = Math.max(3, Math.floor((w - gap * (count - 1)) / count));
      const accent = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#2468ff";
      ctx2d.fillStyle = accent;
      for (let i = 0; i < count; i++) {
        const val = (bins[i * step] || 0) / 255;
        const bh = Math.max(3, Math.round(val * (h - 6)));
        const x = i * (bw + gap);
        ctx2d.globalAlpha = 0.35 + val * 0.65;
        ctx2d.fillRect(x, h - bh - 2, bw, bh);
      }
      ctx2d.globalAlpha = 1;
    };
    vizRaf = requestAnimationFrame(draw);
  }

  function updateAbBar() {
    const dur = video.duration || 0;
    if (abA === null || dur <= 0) {
      seekAb.hidden = true;
      btnAb.textContent = "A–B";
      btnAb.classList.remove("btn-accent");
      return;
    }
    btnAb.classList.add("btn-accent");
    if (abB === null) {
      btnAb.textContent = "A–?";
      seekAb.hidden = false;
      seekAb.style.left = `${(abA / dur) * 100}%`;
      seekAb.style.width = "1px";
    } else {
      btnAb.textContent = "A–B ×";
      seekAb.hidden = false;
      seekAb.style.left = `${(abA / dur) * 100}%`;
      seekAb.style.width = `${Math.max(0.5, ((abB - abA) / dur) * 100)}%`;
    }
  }

  function applyVolume(pct) {
    const v = Math.max(0, Math.min(150, Math.round(pct)));
    volSlider.value = String(v);
    volVal.textContent = video.muted ? "Muted" : `${v}%`;
    if (gainNode) {
      video.volume = 1;
      gainNode.gain.value = video.muted ? 0 : v / 100;
    } else {
      video.volume = Math.min(1, v / 100);
    }
    btnMute.textContent = video.muted || v === 0 ? "🔇" : v < 50 ? "🔉" : "🔊";
  }

  // --- Queue ---
  function renderQueue() {
    queueCount.textContent = String(queue.length);
    queueList.innerHTML = "";
    if (queue.length === 0) {
      const empty = document.createElement("div");
      empty.className = "queue-empty";
      empty.textContent = "Queue is empty. Drop files or click Open to start.";
      queueList.appendChild(empty);
      return;
    }
    queue.forEach((item, idx) => {
      const row = document.createElement("div");
      row.className = "queue-item" + (idx === currentIndex ? " active" : "");

      const num = document.createElement("span");
      num.className = "q-idx";
      num.textContent = String(idx + 1);

      const name = document.createElement("span");
      name.className = "q-name";
      name.title = item.name;
      name.textContent = item.name;

      const del = document.createElement("button");
      del.className = "q-del";
      del.textContent = "×";
      del.title = "Remove";
      del.addEventListener("click", (e) => {
        e.stopPropagation();
        removeTrack(idx);
      });

      row.append(num, name, del);
      row.addEventListener("click", () => playIndex(idx));
      queueList.appendChild(row);
    });
  }

  function removeTrack(idx) {
    const item = queue[idx];
    if (item && item.objectUrl) {
      try { URL.revokeObjectURL(item.objectUrl); } catch (_) {}
    }
    queue.splice(idx, 1);
    if (queue.length === 0) {
      destroyStreams();
      video.pause();
      video.removeAttribute("src");
      video.load();
      currentIndex = -1;
      stage.classList.remove("has-video");
      shell.classList.remove("video-active", "idle-playing");
      audioCard.hidden = true;
      emptyOverlay.hidden = false;
      trackTitle.textContent = "Media Player";
      metaBadge.hidden = true;
    } else if (idx === currentIndex) {
      playIndex(Math.min(idx, queue.length - 1));
    } else if (idx < currentIndex) {
      currentIndex -= 1;
    }
    renderQueue();
  }

  function urlExt(url) {
    try {
      const p = new URL(url).pathname.split("/").pop() || "";
      const dot = p.lastIndexOf(".");
      return dot >= 0 ? p.slice(dot + 1).toUpperCase().slice(0, 6) : "";
    } catch (_) {
      return "";
    }
  }

  function badgeForItem(item) {
    if (item.kind === "hls") return "HLS";
    if (item.kind === "dash") return "DASH";
    if (item.badge) return String(item.badge).toUpperCase().slice(0, 6);
    const fromUrl = urlExt(item.url);
    if (fromUrl) return fromUrl;
    const dot = item.name.lastIndexOf(".");
    if (dot >= 0) return item.name.slice(dot + 1).toUpperCase().slice(0, 6);
    return item.audio ? "AUDIO" : "STREAM";
  }

  function playIndex(idx) {
    if (idx < 0 || idx >= queue.length) return;
    currentIndex = idx;
    const item = queue[idx];
    destroyStreams();
    emptyOverlay.hidden = true;
    trackTitle.textContent = item.name;

    metaBadge.textContent = badgeForItem(item);
    metaBadge.hidden = false;

    if (item.audio) {
      stage.classList.remove("has-video");
      shell.classList.remove("video-active", "idle-playing");
      audioCard.hidden = false;
      audioName.textContent = item.name;
      audioSub.textContent = item.url.startsWith("http") ? "Audio Stream" : "Local Audio";
    } else {
      audioCard.hidden = true;
      stage.classList.add("has-video");
      shell.classList.add("video-active");
      wakeControls();
    }

    ensureAudioGraph(false);
    if (item.kind === "hls" && window.Hls && window.Hls.isSupported()) {
      hlsInstance = new window.Hls({ enableWorker: true, lowLatencyMode: false });
      hlsInstance.on(window.Hls.Events.ERROR, (_, data) => {
        if (!data || !data.fatal) return;
        if (data.type === window.Hls.ErrorTypes.NETWORK_ERROR) {
          showOsd("HLS network error — retrying…");
          hlsInstance.startLoad();
        } else if (data.type === window.Hls.ErrorTypes.MEDIA_ERROR) {
          showOsd("HLS media error — recovering…");
          hlsInstance.recoverMediaError();
        } else {
          showOsd("Stream cannot be played (check link/CORS/DRM)");
          destroyStreams();
        }
      });
      hlsInstance.loadSource(item.url);
      hlsInstance.attachMedia(video);
      hlsInstance.on(window.Hls.Events.MANIFEST_PARSED, () => {
        if (autoPlay) video.play().catch(() => {});
      });
    } else if (item.kind === "dash" && window.dashjs) {
      dashInstance = window.dashjs.MediaPlayer().create();
      dashInstance.on("error", () => {
        showOsd("DASH stream failed to load");
      });
      dashInstance.initialize(video, item.url, autoPlay);
    } else {
      video.src = item.url;
      if (autoPlay) video.play().catch(() => {});
    }
    renderQueue();
  }

  function addFiles(fileList) {
    const files = Array.from(fileList || []);
    let firstAdded = -1;
    for (const f of files) {
      if (isSubName(f.name)) {
        loadSubtitleFile(f);
        continue;
      }
      if (!f.type.startsWith("video/") && !f.type.startsWith("audio/") && !/\.(mkv|mp4|webm|mov|avi|ts|ogv|mp3|flac|wav|ogg|m4a|aac|opus)$/i.test(f.name)) {
        continue;
      }
      const objectUrl = URL.createObjectURL(f);
      const idx = queue.length;
      queue.push({ name: f.name, url: objectUrl, objectUrl, kind: "file", audio: isAudioName(f.name) });
      if (firstAdded === -1) firstAdded = idx;
    }
    if (firstAdded !== -1) {
      playIndex(firstAdded);
    } else {
      renderQueue();
    }
  }

  function openStream(rawUrl, title, forcedKind) {
    let url = (rawUrl || "").trim();
    if (!url) return;
    if (!/^https?:\/\//i.test(url) && !url.startsWith("blob:") && url.includes(".")) {
      url = "https://" + url;
    }
    const fk = (forcedKind || "").trim().toUpperCase();
    const isHls = fk === "HLS" || fk === "M3U8" || /\.m3u8([?#]|$)/i.test(url) || /format=m3u8/i.test(url);
    const isDash = fk === "DASH" || fk === "MPD" || /\.mpd([?#]|$)/i.test(url) || /format=mpd/i.test(url);
    let label = title || "";
    if (!label) {
      try {
        const u = new URL(url);
        label = decodeURIComponent(u.pathname.split("/").filter(Boolean).pop() || u.hostname);
      } catch (_) {
        label = "Stream";
      }
    }
    const badge = isHls ? "HLS" : isDash ? "DASH" : (fk && fk !== "STREAM" && fk !== "MEDIA" ? fk : urlExt(url));
    const item = {
      name: label,
      url,
      objectUrl: null,
      kind: isHls ? "hls" : isDash ? "dash" : "url",
      badge,
      audio: isAudioName(label) || ["MP3", "M4A", "AAC", "FLAC", "WAV", "OGG", "OPUS"].includes(badge),
    };
    queue.push(item);
    playIndex(queue.length - 1);
  }

  // --- Subtitles ---
  const SUB_LANGS = [
    ["en", "English"], ["hi", "हिन्दी"], ["es", "Español"], ["fr", "Français"],
    ["de", "Deutsch"], ["ja", "日本語"], ["zh-CN", "中文"], ["ko", "한국어"],
    ["ar", "العربية"], ["pt", "Português"], ["it", "Italiano"], ["ru", "Русский"],
    ["id", "Indonesia"], ["vi", "Tiếng Việt"], ["tr", "Türkçe"], ["th", "ไทย"],
    ["nl", "Nederlands"], ["pl", "Polski"], ["uk", "Українська"], ["fa", "فارسی"],
    ["ms", "Bahasa Melayu"], ["fil", "Filipino"],
  ];
  SUB_LANGS.forEach(([c, n]) => {
    const opt = document.createElement("option");
    opt.value = c;
    opt.textContent = n;
    subTrLang.appendChild(opt);
  });

  if (window.chrome && window.chrome.webview) {
    window.chrome.webview.addEventListener("message", (ev) => {
      const m = ev && ev.data;
      if (!m || !m.__madify_tr || m.kind !== "batch") return;
      const entry = subTrPending.get(m.rid);
      if (!entry) return;
      subTrPending.delete(m.rid);
      if (m.err) entry.reject(new Error(m.err));
      else entry.resolve(m.items || []);
    });
  }

  function translateBatchViaHost(texts, tl) {
    if (!window.chrome || !window.chrome.webview) {
      return Promise.reject(new Error("Host translator unavailable"));
    }
    return new Promise((resolve, reject) => {
      const rid = ++subTrRid;
      const timer = setTimeout(() => {
        if (subTrPending.delete(rid)) reject(new Error("Translation timed out"));
      }, 20000);
      subTrPending.set(rid, {
        resolve: (items) => { clearTimeout(timer); resolve(items); },
        reject: (err) => { clearTimeout(timer); reject(err); },
      });
      window.chrome.webview.postMessage({ __madify_tr: true, kind: "batch", rid, gen: 1, tl, texts });
    });
  }

  async function translateActiveSubtitles() {
    const track = subTracks[activeSubIndex];
    if (!track || !track.cues.length) { showOsd("Load a subtitle track first"); return; }
    const tl = subTrLang.value || "en";
    btnSubTranslate.disabled = true;
    btnSubTranslate.textContent = "…";
    showOsd(`Translating ${track.cues.length} cues…`);
    try {
      const outCues = [];
      const CHUNK = 28;
      for (let i = 0; i < track.cues.length; i += CHUNK) {
        const slice = track.cues.slice(i, i + CHUNK);
        const texts = slice.map((c) => c.text.replace(/<[^>]+>/g, ""));
        const translated = await translateBatchViaHost(texts, tl);
        slice.forEach((c, idx) => {
          outCues.push({ ...c, text: (translated[idx] || c.text) });
        });
      }
      subTracks.push({ name: `${track.name} · ${tl.toUpperCase()}`, cues: outCues });
      activeSubIndex = subTracks.length - 1;
      renderSubList();
      updateSubtitleText();
      showOsd(`Translated to ${tl.toUpperCase()}`);
    } catch (err) {
      showOsd(`Translate failed: ${err && err.message ? err.message : "error"}`);
    } finally {
      btnSubTranslate.disabled = false;
      btnSubTranslate.textContent = "Translate";
    }
  }

  async function loadSubtitleUrl(url) {
    try {
      const res = await fetch(url);
      if (!res.ok) return;
      const text = await res.text();
      const parser = window.SrtParser;
      const tail = url.split("/").pop().split("?")[0] || "auto-sub.vtt";
      const cues = parser ? parser.parseSubtitles(text, tail, 0) : [];
      if (!cues.length) return;
      subTracks.push({ name: tail, cues });
      activeSubIndex = subTracks.length - 1;
      renderSubList();
      updateSubtitleText();
      showOsd(`Subtitles loaded: ${tail}`);
    } catch (_) {}
  }

  function loadSubtitleFile(file) {
    const reader = new FileReader();
    reader.onload = () => {
      const parser = window.SrtParser;
      const cues = parser ? parser.parseSubtitles(String(reader.result || ""), file.name, 0) : [];
      if (!cues.length) { showOsd("No subtitle cues found"); return; }
      subTracks.push({ name: file.name, cues });
      activeSubIndex = subTracks.length - 1;
      renderSubList();
      showOsd(`Subtitles: ${file.name}`);
    };
    reader.readAsText(file);
  }

  function renderSubList() {
    subList.innerHTML = "";
    const addOpt = (label, idx) => {
      const el = document.createElement("div");
      el.className = "sub-item" + (idx === activeSubIndex ? " active" : "");
      el.textContent = label;
      el.addEventListener("click", () => {
        activeSubIndex = idx;
        updateSubtitleText();
        renderSubList();
      });
      subList.appendChild(el);
    };
    addOpt("Off", -1);
    subTracks.forEach((t, i) => addOpt(t.name, i));
  }

  function updateSubtitleText() {
    if (activeSubIndex < 0 || !subTracks[activeSubIndex]) {
      subtitleBox.hidden = true;
      subtitleBox.textContent = "";
      return;
    }
    const t = video.currentTime + subOffset;
    const cue = subTracks[activeSubIndex].cues.find((c) => t >= c.start && t <= c.end);
    if (cue && cue.text) {
      subtitleBox.textContent = cue.text.replace(/<[^>]+>/g, "");
      subtitleBox.hidden = false;
    } else {
      subtitleBox.hidden = true;
    }
  }

  // --- Build EQ Bands ---
  const BAND_LABELS = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
  EQ_FREQS.forEach((_, idx) => {
    const col = document.createElement("div");
    col.className = "eq-col";
    const slider = document.createElement("input");
    slider.type = "range";
    slider.min = "-12";
    slider.max = "12";
    slider.step = "0.5";
    slider.value = "0";
    slider.addEventListener("input", () => {
      ensureAudioGraph(true);
      if (filters[idx]) filters[idx].gain.value = Number(slider.value) || 0;
    });
    const lbl = document.createElement("span");
    lbl.textContent = BAND_LABELS[idx];
    col.append(slider, lbl);
    eqBands.appendChild(col);
    eqSliders.push(slider);
  });

  eqPreset.addEventListener("change", () => {
    ensureAudioGraph(true);
    const vals = EQ_PRESETS[eqPreset.value] || EQ_PRESETS.flat;
    vals.forEach((v, i) => {
      eqSliders[i].value = String(v);
      if (filters[i]) filters[i].gain.value = v;
    });
  });

  $("btnEqReset").addEventListener("click", () => {
    eqPreset.value = "flat";
    eqPreset.dispatchEvent(new Event("change"));
  });

  compToggle.addEventListener("change", () => {
    ensureAudioGraph(true);
    if (!compNode) return;
    compNode.threshold.value = compToggle.checked ? -24 : 0;
    compNode.ratio.value = compToggle.checked ? 12 : 1;
    showOsd(compToggle.checked ? "Night mode on" : "Night mode off");
  });

  // --- Wire UI ---
  $("btnOpenFiles").addEventListener("click", () => fileInput.click());
  $("btnHeroFiles").addEventListener("click", () => fileInput.click());
  $("btnOpenFolder").addEventListener("click", () => folderInput.click());
  $("btnHeroFolder").addEventListener("click", () => folderInput.click());
  $("btnLoadSub").addEventListener("click", () => subInput.click());

  fileInput.addEventListener("change", (e) => { addFiles(e.target.files); e.target.value = ""; });
  folderInput.addEventListener("change", (e) => { addFiles(e.target.files); e.target.value = ""; });
  subInput.addEventListener("change", (e) => {
    Array.from(e.target.files || []).forEach(loadSubtitleFile);
    e.target.value = "";
  });

  streamForm.addEventListener("submit", (e) => {
    e.preventDefault();
    openStream(streamInput.value);
    streamInput.value = "";
  });

  $("btnQueue").addEventListener("click", () => queueDrawer.classList.toggle("open"));
  $("btnCloseQueue").addEventListener("click", () => queueDrawer.classList.remove("open"));
  $("btnSub").addEventListener("click", () => {
    eqPopover.hidden = true;
    subPopover.hidden = !subPopover.hidden;
  });
  $("btnCloseSub").addEventListener("click", () => { subPopover.hidden = true; });
  $("btnEq").addEventListener("click", () => {
    subPopover.hidden = true;
    eqPopover.hidden = !eqPopover.hidden;
  });
  $("btnCloseEq").addEventListener("click", () => { eqPopover.hidden = true; });

  $("btnSubMinus").addEventListener("click", () => {
    subOffset = Math.round((subOffset - 0.5) * 10) / 10;
    subOffsetVal.textContent = `${subOffset.toFixed(1)}s`;
    updateSubtitleText();
  });
  $("btnSubPlus").addEventListener("click", () => {
    subOffset = Math.round((subOffset + 0.5) * 10) / 10;
    subOffsetVal.textContent = `${subOffset.toFixed(1)}s`;
    updateSubtitleText();
  });
  btnSubTranslate.addEventListener("click", translateActiveSubtitles);
  btnAb.addEventListener("click", () => {
    if (!video.duration) { showOsd("Load media first"); return; }
    if (abA === null) {
      abA = video.currentTime;
      abB = null;
      showOsd(`Loop A set at ${fmtTime(abA)}`);
    } else if (abB === null) {
      if (video.currentTime > abA + 0.5) {
        abB = video.currentTime;
        showOsd(`A–B Loop: ${fmtTime(abA)} → ${fmtTime(abB)}`);
      } else {
        abA = null;
        showOsd("A–B Loop cleared");
      }
    } else {
      abA = null;
      abB = null;
      showOsd("A–B Loop cleared");
    }
    updateAbBar();
  });

  btnShuffle.addEventListener("click", () => {
    if (queue.length < 2) return;
    shuffled = !shuffled;
    btnShuffle.classList.toggle("btn-accent", shuffled);
    if (shuffled) {
      const cur = queue[currentIndex];
      for (let i = queue.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [queue[i], queue[j]] = [queue[j], queue[i]];
      }
      currentIndex = queue.indexOf(cur);
      renderQueue();
      showOsd("Shuffled queue");
    }
  });

  btnLoop.addEventListener("click", () => {
    loopMode = loopMode === "off" ? "all" : loopMode === "all" ? "one" : "off";
    btnLoop.textContent = `Loop: ${loopMode === "off" ? "Off" : loopMode === "all" ? "All" : "One"}`;
    btnLoop.classList.toggle("btn-accent", loopMode !== "off");
  });

  $("btnClearQueue").addEventListener("click", () => {
    queue.forEach((it) => { if (it.objectUrl) try { URL.revokeObjectURL(it.objectUrl); } catch (_) {} });
    queue = [];
    currentIndex = -1;
    destroyStreams();
    video.pause();
    video.removeAttribute("src");
    video.load();
    stage.classList.remove("has-video");
    shell.classList.remove("video-active", "idle-playing");
    audioCard.hidden = true;
    emptyOverlay.hidden = false;
    trackTitle.textContent = "Media Player";
    metaBadge.hidden = true;
    renderQueue();
  });

  // Playback Controls
  const togglePlay = () => {
    if (!video.src && !hlsInstance && !dashInstance) return;
    if (video.paused) { ensureAudioGraph(); video.play().catch(() => {}); }
    else video.pause();
  };

  btnPlay.addEventListener("click", togglePlay);
  video.addEventListener("click", togglePlay);
  video.addEventListener("dblclick", () => $("btnFull").click());
  $("btnBack").addEventListener("click", () => { video.currentTime = Math.max(0, video.currentTime - 10); showOsd("-10s"); });
  $("btnFwd").addEventListener("click", () => { video.currentTime = Math.min(video.duration || 0, video.currentTime + 10); showOsd("+10s"); });
  $("btnPrev").addEventListener("click", () => { if (currentIndex > 0) playIndex(currentIndex - 1); });
  $("btnNext").addEventListener("click", () => {
    if (currentIndex < queue.length - 1) playIndex(currentIndex + 1);
    else if (loopMode === "all" && queue.length) playIndex(0);
  });

  video.addEventListener("play", () => { btnPlay.textContent = "❚❚"; audioDisc.classList.remove("paused"); });
  video.addEventListener("pause", () => { btnPlay.textContent = "▶"; audioDisc.classList.add("paused"); });
  video.addEventListener("error", () => {
    const code = video.error ? video.error.code : 0;
    const msg = code === 2 ? "Network error loading media"
      : code === 3 ? "Decode error (unsupported codec)"
      : code === 4 ? "Source not supported or blocked (check URL)"
      : "Playback error";
    showOsd(msg);
  });
  video.addEventListener("ended", () => {
    if (loopMode === "one") { video.currentTime = 0; video.play().catch(() => {}); }
    else if (currentIndex < queue.length - 1) playIndex(currentIndex + 1);
    else if (loopMode === "all" && queue.length) playIndex(0);
  });
  video.addEventListener("timeupdate", () => {
    const dur = video.duration || 0;
    if (abA !== null && abB !== null && video.currentTime >= abB) {
      video.currentTime = abA;
    }
    const pct = dur > 0 ? (video.currentTime / dur) * 100 : 0;
    seekFill.style.width = `${pct}%`;
    curTime.textContent = fmtTime(video.currentTime);
    totTime.textContent = fmtTime(dur);
    if (video.buffered.length && dur > 0) {
      seekBuf.style.width = `${(video.buffered.end(video.buffered.length - 1) / dur) * 100}%`;
    }
    updateAbBar();
    updateSubtitleText();
  });

  // Seek bar
  const seekAt = (e) => {
    const r = seekRow.getBoundingClientRect();
    const frac = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
    return frac;
  };
  seekRow.addEventListener("click", (e) => {
    if (video.duration) video.currentTime = seekAt(e) * video.duration;
  });
  seekRow.addEventListener("mousemove", (e) => {
    const frac = seekAt(e);
    seekTip.style.left = `${frac * 100}%`;
    seekTip.textContent = fmtTime((video.duration || 0) * frac);
  });

  // Volume, Speed, Aspect, Snap, PiP, Fullscreen
  btnMute.addEventListener("click", () => { video.muted = !video.muted; applyVolume(Number(volSlider.value)); });
  volSlider.addEventListener("input", () => { video.muted = false; applyVolume(Number(volSlider.value)); });
  speedSelect.addEventListener("change", () => { video.playbackRate = Number(speedSelect.value) || 1; showOsd(`${video.playbackRate}×`); });
  aspectSelect.addEventListener("change", () => {
    const v = aspectSelect.value;
    video.style.objectFit = v === "cover" ? "cover" : v === "contain" ? "contain" : "fill";
    video.style.aspectRatio = v === "16-9" ? "16 / 9" : v === "4-3" ? "4 / 3" : "";
  });

  $("btnSnap").addEventListener("click", () => {
    if (!video.videoWidth) { showOsd("No video frame"); return; }
    const c = document.createElement("canvas");
    c.width = video.videoWidth;
    c.height = video.videoHeight;
    c.getContext("2d").drawImage(video, 0, 0);
    const a = document.createElement("a");
    a.download = `browso-snapshot-${Date.now()}.png`;
    a.href = c.toDataURL("image/png");
    a.click();
    showOsd("Snapshot saved");
  });

  $("btnPip").addEventListener("click", () => {
    if (document.pictureInPictureElement) document.exitPictureInPicture().catch(() => {});
    else if (video.readyState >= 1 && video.requestPictureInPicture) video.requestPictureInPicture().catch(() => {});
  });

  $("btnFull").addEventListener("click", () => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    else shell.requestFullscreen().catch(() => {});
  });

  // Drag & Drop anywhere
  ["dragenter", "dragover"].forEach((ev) => {
    window.addEventListener(ev, (e) => {
      e.preventDefault();
      emptyOverlay.classList.add("dragover");
    });
  });
  ["dragleave", "drop"].forEach((ev) => {
    window.addEventListener(ev, (e) => {
      e.preventDefault();
      emptyOverlay.classList.remove("dragover");
    });
  });
  window.addEventListener("drop", (e) => {
    if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length) {
      addFiles(e.dataTransfer.files);
    }
  });

  // Keyboard shortcuts
  window.addEventListener("keydown", (e) => {
    wakeControls();
    if (["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement.tagName)) return;
    switch (e.key.toLowerCase()) {
      case " ": case "k": e.preventDefault(); togglePlay(); break;
      case "arrowleft": video.currentTime = Math.max(0, video.currentTime - 5); showOsd("-5s"); break;
      case "arrowright": video.currentTime = Math.min(video.duration || 0, video.currentTime + 5); showOsd("+5s"); break;
      case "j": video.currentTime = Math.max(0, video.currentTime - 10); showOsd("-10s"); break;
      case "l": video.currentTime = Math.min(video.duration || 0, video.currentTime + 10); showOsd("+10s"); break;
      case "arrowup": e.preventDefault(); applyVolume(Number(volSlider.value) + 5); showOsd(`Volume ${volSlider.value}%`); break;
      case "arrowdown": e.preventDefault(); applyVolume(Number(volSlider.value) - 5); showOsd(`Volume ${volSlider.value}%`); break;
      case "m": btnMute.click(); showOsd(video.muted ? "Muted" : "Unmuted"); break;
      case "f": $("btnFull").click(); break;
      case "p": $("btnPip").click(); break;
      case "q": queueDrawer.classList.toggle("open"); break;
      case "s": $("btnSub").click(); break;
      case "c": $("btnSnap").click(); break;
      case "[": video.playbackRate = Math.max(0.5, +(video.playbackRate - 0.25).toFixed(2)); speedSelect.value = String(video.playbackRate); showOsd(`${video.playbackRate}×`); break;
      case "]": video.playbackRate = Math.min(2.5, +(video.playbackRate + 0.25).toFixed(2)); speedSelect.value = String(video.playbackRate); showOsd(`${video.playbackRate}×`); break;
      case "n": if (e.shiftKey) $("btnPrev").click(); else $("btnNext").click(); break;
      case "escape": queueDrawer.classList.remove("open"); subPopover.hidden = true; eqPopover.hidden = true; break;
    }
  });

  // Boot query params (?theme=...&volume=...&speed=...&fit=...&loop=...&autoplay=...&src=...&name=...)
  renderQueue();
  renderSubList();
  applyVolume(100);
  try {
    const p = new URLSearchParams(window.location.search);
    const t = p.get("theme");
    const ac = p.get("accent");
    const ach = p.get("accentHover");
    window.browsoApplyTheme(t, (ac || ach) ? {
      accent: ac ? "#" + ac.replace("#", "") : undefined,
      accentHover: ach ? "#" + ach.replace("#", "") : undefined,
    } : null);
    const vol = Number(p.get("volume"));
    if (Number.isFinite(vol) && vol > 0) applyVolume(vol);
    const spd = Number(p.get("speed"));
    if (Number.isFinite(spd) && spd >= 0.5 && spd <= 2.5) {
      video.playbackRate = spd;
      speedSelect.value = String(spd);
    }
    const fit = p.get("fit");
    if (fit === "contain" || fit === "cover" || fit === "16-9" || fit === "4-3") {
      aspectSelect.value = fit;
      video.style.objectFit = fit === "cover" ? "cover" : fit === "contain" ? "contain" : "fill";
      video.style.aspectRatio = fit === "16-9" ? "16 / 9" : fit === "4-3" ? "4 / 3" : "";
    }
    const lp = p.get("loop");
    if (lp === "off" || lp === "all" || lp === "one") {
      loopMode = lp;
      btnLoop.textContent = `Loop: ${lp === "off" ? "Off" : lp === "all" ? "All" : "One"}`;
      btnLoop.classList.toggle("btn-accent", lp !== "off");
    }
    if (p.get("autoplay") === "0") autoPlay = false;
    const trL = p.get("trLang");
    if (trL && Array.from(subTrLang.options).some((o) => o.value === trL)) {
      subTrLang.value = trL;
    }
    const subUrl = p.get("sub");
    if (subUrl) loadSubtitleUrl(subUrl);
    const src = p.get("src");
    if (src) {
      openStream(src, p.get("name") || undefined, p.get("kind") || undefined);
    }
  } catch (_) {}
})();
