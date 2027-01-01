/* Browso Web Recorder — WebView2 getDisplayMedia + MediaRecorder mini-app */
(function () {
  "use strict";

  const $ = (id) => document.getElementById(id);

  window.browsoApplyTheme = function (theme, palette) {
    if (theme && ["light", "sepia", "nordic", "dark", "black"].includes(theme)) {
      document.documentElement.setAttribute("data-theme", theme);
    }
    if (palette) {
      const r = document.documentElement.style;
      if (palette.page) r.setProperty("--bg", palette.page);
      if (palette.bar) r.setProperty("--bar", palette.bar);
      if (palette.field) r.setProperty("--surface", palette.field);
      if (palette.hover) r.setProperty("--hover", palette.hover);
      if (palette.text) r.setProperty("--text", palette.text);
      if (palette.dim) r.setProperty("--muted", palette.dim);
      if (palette.accent) r.setProperty("--accent", palette.accent);
      if (palette.accentHover) r.setProperty("--accent-hover", palette.accentHover);
    }
  };

  const stage = document.querySelector(".stage");
  const preview = $("preview");
  const emptyCard = $("emptyCard");
  const savedCard = $("savedCard");
  const savedInfo = $("savedInfo");
  const noticeEl = $("notice");
  const audioWarn = $("audioWarn");
  const statusBadge = $("statusBadge");
  const recDot = $("recDot");
  const timerEl = $("timer");
  const sizeLabel = $("sizeLabel");
  const btnStart = $("btnStart");
  const btnStartHero = $("btnStartHero");
  const btnPause = $("btnPause");
  const btnStop = $("btnStop");
  const optSysAudio = $("optSysAudio");
  const optMic = $("optMic");

  let recorder = null;
  let displayStream = null;
  let micStream = null;
  let audioCtx = null;
  let sessionId = "";
  let elapsedSec = 0;
  let timerId = null;
  let totalBytes = 0;
  let chunkErrors = 0;
  let sendChain = Promise.resolve();
  let lastSavedPath = "";
  let sharedView = null;
  let sbSeq = 0;
  const sbAcks = new Map();

  if (window.chrome && window.chrome.webview) {
    window.chrome.webview.addEventListener("sharedbufferreceived", (ev) => {
      try {
        if (ev.additionalData && ev.additionalData.__browso_rec_sb) {
          sharedView = new Uint8Array(ev.getBuffer());
        }
      } catch (_) {}
    });
    window.chrome.webview.postMessage({ __browso_rec: "init_sb" });
  }

  window.__browsoRecAck = function (seq) {
    const fn = sbAcks.get(seq);
    if (fn) {
      sbAcks.delete(seq);
      fn();
    }
  };

  async function sendChunkFast(idCopy, chunk) {
    if (sharedView && sharedView.byteLength > 0) {
      const raw = new Uint8Array(await chunk.arrayBuffer());
      const cap = sharedView.byteLength;
      for (let off = 0; off < raw.byteLength; off += cap) {
        const end = Math.min(off + cap, raw.byteLength);
        const len = end - off;
        sharedView.set(raw.subarray(off, end), 0);
        const seq = ++sbSeq;
        await new Promise((resolve, reject) => {
          const t = setTimeout(() => {
            if (sbAcks.delete(seq)) reject(new Error("SharedBuffer ack timeout"));
          }, 15000);
          sbAcks.set(seq, () => { clearTimeout(t); resolve(); });
          postHost({ __browso_rec: "chunk_sb", id: idCopy, len, seq });
        });
      }
      return;
    }
    const b64 = await blobToBase64(chunk);
    postHost({ __browso_rec: "chunk", id: idCopy, data: b64 });
  }

  function postHost(payload) {
    if (window.chrome && window.chrome.webview) {
      window.chrome.webview.postMessage(payload);
    }
  }

  function showNotice(text, isError) {
    if (!text) {
      noticeEl.hidden = true;
      noticeEl.textContent = "";
      noticeEl.classList.remove("error");
      return;
    }
    noticeEl.textContent = text;
    noticeEl.classList.toggle("error", !!isError);
    noticeEl.hidden = false;
  }

  function formatTime(s) {
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = s % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return h > 0 ? `${pad(h)}:${pad(m)}:${pad(sec)}` : `${pad(m)}:${pad(sec)}`;
  }

  function formatBytes(b) {
    if (b >= 1048576) return `${(b / 1048576).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(b / 1024))} KB`;
  }

  function pickMime(hasAudio) {
    const prefs = hasAudio
      ? ["video/webm;codecs=vp9,opus", "video/webm;codecs=vp8,opus", "video/webm"]
      : ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm"];
    for (const m of prefs) {
      if (window.MediaRecorder && MediaRecorder.isTypeSupported(m)) return m;
    }
    return "";
  }

  function blobToBase64(blob) {
    return new Promise((resolve, reject) => {
      const fr = new FileReader();
      fr.onload = () => {
        const res = String(fr.result || "");
        const idx = res.indexOf(",");
        resolve(idx >= 0 ? res.slice(idx + 1) : res);
      };
      fr.onerror = () => reject(fr.error || new Error("FileReader failed"));
      fr.readAsDataURL(blob);
    });
  }

  function stopTracks() {
    [displayStream, micStream].forEach((s) => {
      if (s) s.getTracks().forEach((t) => t.stop());
    });
    displayStream = null;
    micStream = null;
    if (audioCtx) {
      audioCtx.close().catch(() => {});
      audioCtx = null;
    }
    preview.srcObject = null;
    audioWarn.hidden = true;
  }

  function setUiRecording(on, paused) {
    stage.classList.toggle("live", on);
    emptyCard.hidden = on || savedCard.hidden === false;
    recDot.hidden = !on || paused;
    btnPause.hidden = !on;
    btnStop.hidden = !on;
    btnStart.hidden = on;
    btnPause.textContent = paused ? "Resume" : "Pause";
    statusBadge.textContent = on ? (paused ? "Paused" : "Recording") : "Ready";
    statusBadge.classList.toggle("live", on && !paused);
  }

  function createRecorder(stream, hasAudio) {
    const mime = pickMime(hasAudio);
    if (mime) {
      try {
        return new MediaRecorder(stream, {
          mimeType: mime,
          videoBitsPerSecond: 6_000_000,
          audioBitsPerSecond: hasAudio ? 128_000 : undefined,
        });
      } catch (_) {}
    }
    return new MediaRecorder(stream);
  }

  async function startCapture() {
    try {
      showNotice("", false);
      audioWarn.hidden = true;
      savedCard.hidden = true;
      emptyCard.hidden = true;

      const wantAudio = !!optSysAudio.checked;
      displayStream = await navigator.mediaDevices.getDisplayMedia({
        video: { frameRate: { ideal: 30, max: 60 } },
        audio: wantAudio ? { echoCancellation: false, noiseSuppression: false, autoGainControl: false } : false,
      });

      const tracks = [...displayStream.getVideoTracks()];
      const audioSources = [];
      const sysTracks = displayStream.getAudioTracks();
      if (wantAudio && sysTracks.length > 0) {
        audioSources.push(new MediaStream(sysTracks));
      }
      if (optMic.checked) {
        try {
          micStream = await navigator.mediaDevices.getUserMedia({ audio: true });
          audioSources.push(micStream);
        } catch (micErr) {
          showNotice(`Microphone unavailable (${micErr && micErr.message ? micErr.message : "denied"}). Continuing without mic.`, false);
        }
      }

      if (audioSources.length === 1) {
        audioSources[0].getAudioTracks().forEach((t) => tracks.push(t));
      } else if (audioSources.length > 1) {
        audioCtx = new AudioContext();
        if (audioCtx.state === "suspended") {
          await audioCtx.resume();
        }
        const dest = audioCtx.createMediaStreamDestination();
        audioSources.forEach((s) => audioCtx.createMediaStreamSource(s).connect(dest));
        dest.stream.getAudioTracks().forEach((t) => tracks.push(t));
      }

      const finalStream = new MediaStream(tracks);
      const hasAudio = finalStream.getAudioTracks().length > 0;
      if (wantAudio && sysTracks.length === 0) {
        audioWarn.hidden = false;
      }

      preview.srcObject = displayStream;
      displayStream.getVideoTracks()[0].addEventListener("ended", () => {
        if (recorder && recorder.state !== "inactive") stopCapture();
      });

      sessionId = `web-${Date.now()}`;
      totalBytes = 0;
      chunkErrors = 0;
      elapsedSec = 0;
      sendChain = Promise.resolve();
      timerEl.textContent = "00:00";
      sizeLabel.textContent = "0 KB";

      postHost({ __browso_rec: "start", id: sessionId, ext: "webm" });

      recorder = createRecorder(finalStream, hasAudio);

      recorder.ondataavailable = (ev) => {
        if (!ev.data || ev.data.size === 0) return;
        const chunk = ev.data;
        totalBytes += chunk.size;
        sizeLabel.textContent = formatBytes(totalBytes);
        const idCopy = sessionId;
        sendChain = sendChain
          .then(() => sendChunkFast(idCopy, chunk))
          .catch(() => {
            chunkErrors += 1;
          });
      };

      recorder.onerror = (ev) => {
        const msg = (ev && ev.error && ev.error.message) || "MediaRecorder error";
        showNotice(`Recording error: ${msg}`, true);
        stopCapture();
      };

      recorder.onstop = () => {
        const idCopy = sessionId;
        const durMs = elapsedSec * 1000;
        const bytes = totalBytes;
        const hadErrors = chunkErrors > 0;
        clearInterval(timerId);
        timerId = null;
        stopTracks();
        statusBadge.textContent = "Saving…";
        sendChain.then(() => {
          postHost({
            __browso_rec: "finish",
            id: idCopy,
            duration_ms: durMs,
            bytes,
            had_errors: hadErrors,
          });
        });
      };

      recorder.start(1000);
      setUiRecording(true, false);
      timerId = setInterval(() => {
        if (recorder && recorder.state === "recording") {
          elapsedSec += 1;
          timerEl.textContent = formatTime(elapsedSec);
        }
      }, 1000);
    } catch (err) {
      stopTracks();
      emptyCard.hidden = false;
      setUiRecording(false, false);
      const isCancel = err && (err.name === "NotAllowedError" || err.name === "AbortError");
      statusBadge.textContent = isCancel ? "Canceled" : "Error";
      if (!isCancel) {
        showNotice(`Failed to start recording: ${err && err.message ? err.message : String(err)}`, true);
      }
    }
  }

  function stopCapture() {
    if (recorder && recorder.state !== "inactive") {
      try {
        recorder.stop();
      } catch (_) {}
    }
    setUiRecording(false, false);
  }

  window.__browsoRecSaved = function (fileName, path, bytes) {
    lastSavedPath = path || "";
    savedInfo.textContent = `${fileName} (${formatBytes(bytes || totalBytes)})`;
    emptyCard.hidden = true;
    savedCard.hidden = false;
    statusBadge.textContent = "Saved";
    statusBadge.classList.remove("live");
    showNotice("", false);
  };

  window.__browsoRecError = function (msg) {
    emptyCard.hidden = false;
    savedCard.hidden = true;
    statusBadge.textContent = "Save failed";
    statusBadge.classList.remove("live");
    showNotice(`Could not save recording: ${msg || "unknown error"}. Try Record MP4 (Native) for reliable web + system audio capture.`, true);
  };

  btnStart.addEventListener("click", startCapture);
  btnStartHero.addEventListener("click", startCapture);
  btnStop.addEventListener("click", stopCapture);
  btnPause.addEventListener("click", () => {
    if (!recorder) return;
    if (recorder.state === "recording") {
      recorder.pause();
      setUiRecording(true, true);
    } else if (recorder.state === "paused") {
      recorder.resume();
      setUiRecording(true, false);
    }
  });
  $("btnPlaySaved").addEventListener("click", () => {
    if (lastSavedPath) postHost({ __browso_rec: "play", path: lastSavedPath });
  });
  $("btnRecordAgain").addEventListener("click", () => {
    savedCard.hidden = true;
    emptyCard.hidden = false;
    statusBadge.textContent = "Ready";
    showNotice("", false);
  });
  $("btnBackHub").addEventListener("click", () => postHost({ __browso_rec: "hub" }));
  $("btnDownloads").addEventListener("click", () => postHost({ __browso_rec: "downloads" }));
})();
