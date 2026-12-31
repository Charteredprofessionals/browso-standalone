/**
 * Cockpit Media Player — Native SRT, WebVTT & ASS Subtitle Engine
 * Robust, zero-dependency client-side parser with timestamp shifting.
 */
(function (root, factory) {
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.SrtParser = factory();
  }
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  /**
   * Convert an SRT or ASS timestamp string (00:01:20,500 or 0:01:20.50) to seconds.
   * @param {string} timestampStr 
   * @returns {number} seconds
   */
  function timestampToSeconds(timestampStr) {
    if (!timestampStr) return 0;
    const clean = timestampStr.trim().replace(",", ".");
    const parts = clean.split(":");
    if (parts.length === 3) {
      const hours = parseFloat(parts[0]) || 0;
      const mins = parseFloat(parts[1]) || 0;
      const secs = parseFloat(parts[2]) || 0;
      return hours * 3600 + mins * 60 + secs;
    } else if (parts.length === 2) {
      const mins = parseFloat(parts[0]) || 0;
      const secs = parseFloat(parts[1]) || 0;
      return mins * 60 + secs;
    }
    return parseFloat(clean) || 0;
  }

  /**
   * Convert seconds to a WebVTT timestamp (00:01:20.500).
   * @param {number} totalSeconds 
   * @returns {string} WebVTT formatted timestamp
   */
  function secondsToVttTimestamp(totalSeconds) {
    const s = Math.max(0, totalSeconds || 0);
    const hours = Math.floor(s / 3600);
    const mins = Math.floor((s % 3600) / 60);
    const secs = Math.floor(s % 60);
    const ms = Math.floor((s - Math.floor(s)) * 1000);

    const hh = String(hours).padStart(2, "0");
    const mm = String(mins).padStart(2, "0");
    const ss = String(secs).padStart(2, "0");
    const mmm = String(ms).padStart(3, "0");

    return `${hh}:${mm}:${ss}.${mmm}`;
  }

  /**
   * Parse an SRT subtitle text into structured cue items.
   * @param {string} srtContent 
   * @param {number} offsetSeconds - Optional timing offset to shift cues
   * @returns {Array<{id: string, start: number, end: number, text: string}>}
   */
  function parseSrt(srtContent, offsetSeconds = 0) {
    if (!srtContent || typeof srtContent !== "string") return [];

    const normalized = srtContent.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
    const blocks = normalized.trim().split(/\n\s*\n/);
    const cues = [];

    for (const block of blocks) {
      const lines = block.split("\n").map(l => l.trim()).filter(Boolean);
      if (lines.length < 2) continue;

      let id = "";
      let timeLine = "";
      let textLines = [];

      if (lines[0].includes("-->")) {
        timeLine = lines[0];
        textLines = lines.slice(1);
      } else {
        id = lines[0];
        timeLine = lines[1] || "";
        textLines = lines.slice(2);
      }

      if (!timeLine.includes("-->")) continue;

      const [startStr, endStr] = timeLine.split("-->").map(s => s.trim());
      const rawStart = timestampToSeconds(startStr);
      const rawEnd = timestampToSeconds(endStr);

      const start = Math.max(0, rawStart + offsetSeconds);
      const end = Math.max(start + 0.05, rawEnd + offsetSeconds);
      const text = textLines.join("\n");
      const cueId = (id && id.trim()) ? id.trim() : `cue_${cues.length + 1}`;
      cues.push({ id: cueId, start, end, text });
    }

    return cues;
  }

  /**
   * Parse an ASS / SSA subtitle text into structured cue items.
   * @param {string} assContent 
   * @param {number} offsetSeconds 
   * @returns {Array<{id: string, start: number, end: number, text: string}>}
   */
  function parseAss(assContent, offsetSeconds = 0) {
    if (!assContent || typeof assContent !== "string") return [];

    const normalized = assContent.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
    const lines = normalized.split("\n");
    const cues = [];
    let inEvents = false;
    let formatFields = [];

    for (let line of lines) {
      line = line.trim();
      if (!line || line.startsWith(";")) continue;

      if (line.toLowerCase() === "[events]") {
        inEvents = true;
        continue;
      }
      if (line.startsWith("[") && line.endsWith("]")) {
        inEvents = false;
        continue;
      }

      if (inEvents) {
        if (line.toLowerCase().startsWith("format:")) {
          formatFields = line.substring(7).split(",").map(f => f.trim().toLowerCase());
        } else if (line.toLowerCase().startsWith("dialogue:")) {
          const rawContent = line.substring(9).trim();
          const parts = rawContent.split(",");
          let startIndex = 1;
          let endIndex = 2;
          let textIndex = 9;

          if (formatFields.length > 0) {
            startIndex = formatFields.indexOf("start");
            endIndex = formatFields.indexOf("end");
            textIndex = formatFields.indexOf("text");
          }

          if (startIndex >= 0 && endIndex >= 0 && parts.length > Math.max(startIndex, endIndex)) {
            const startStr = parts[startIndex].trim();
            const endStr = parts[endIndex].trim();
            const rawText = parts.slice(textIndex >= 0 ? textIndex : 9).join(",");
            const cleanText = rawText.replace(/\{[^}]+\}/g, "").replace(/\\N/gi, "\n").replace(/\\n/g, "\n").trim();

            const rawStart = timestampToSeconds(startStr);
            const rawEnd = timestampToSeconds(endStr);
            const start = Math.max(0, rawStart + offsetSeconds);
            const end = Math.max(start + 0.05, rawEnd + offsetSeconds);

            if (cleanText) {
              cues.push({
                id: `ass_${cues.length + 1}`,
                start,
                end,
                text: cleanText
              });
            }
          }
        }
      }
    }
    return cues;
  }

  /**
   * Unified subtitle parser supporting SRT, WebVTT, ASS, and SSA.
   * Accepts (content, filenameOrExt) or (filenameOrExt, content).
   * @param {string} content 
   * @param {string} filenameOrExt 
   * @param {number} offsetSeconds 
   * @returns {Array<{id: string, start: number, end: number, text: string}>}
   */
  function parseSubtitles(content, filenameOrExt = "", offsetSeconds = 0) {
    if (!content) return [];
    let text = content;
    let hint = typeof filenameOrExt === "string" ? filenameOrExt.toLowerCase() : "";

    // Allow flexible parameter order: parseSubtitles("movie.ass", assContent)
    if (typeof content === "string" && typeof filenameOrExt === "string") {
      if ((content.endsWith(".srt") || content.endsWith(".ass") || content.endsWith(".ssa") || content.endsWith(".vtt")) &&
          filenameOrExt.length > content.length) {
        hint = content.toLowerCase();
        text = filenameOrExt;
      }
    }

    const isAss = hint.endsWith(".ass") || hint.endsWith(".ssa") || text.includes("[Events]") || text.includes("[Script Info]");
    if (isAss) {
      return parseAss(text, offsetSeconds);
    }
    return parseSrt(text, offsetSeconds);
  }

  /**
   * Convert an SRT, VTT, or ASS string directly into a standard WebVTT string.
   * @param {string} subtitleText 
   * @param {number} offsetSeconds 
   * @returns {string} WebVTT formatted string
   */
  function srtToWebVtt(subtitleText, offsetSeconds = 0) {
    if (!subtitleText) return "WEBVTT\n\n";

    if (subtitleText.trim().startsWith("WEBVTT") && offsetSeconds === 0) {
      return subtitleText;
    }

    const cues = parseSubtitles(subtitleText, "", offsetSeconds);
    let vtt = "WEBVTT - Cockpit Media Player Subtitles\n\n";

    for (let i = 0; i < cues.length; i++) {
      const cue = cues[i];
      const startVtt = secondsToVttTimestamp(cue.start);
      const endVtt = secondsToVttTimestamp(cue.end);
      vtt += `${i + 1}\n${startVtt} --> ${endVtt}\n${cue.text}\n\n`;
    }

    return vtt;
  }

  /**
   * Convert subtitle text directly into an object URL suitable for <track src="...">.
   * @param {string} subtitleText 
   * @param {number} offsetSeconds 
   * @returns {string} Blob URL
   */
  function createVttBlobUrl(subtitleText, offsetSeconds = 0) {
    const vtt = srtToWebVtt(subtitleText, offsetSeconds);
    const blob = new Blob([vtt], { type: "text/vtt" });
    return URL.createObjectURL(blob);
  }

  return {
    timestampToSeconds,
    secondsToVttTimestamp,
    parseSrt,
    parseAss,
    parseSubtitles,
    srtToWebVtt,
    createVttBlobUrl
  };
});
