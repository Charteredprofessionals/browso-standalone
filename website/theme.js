// Browso v1.3.0 — Shared Whole-Site Live Theme & Style Persistence
(function () {
  const ACCENTS = {
    Fire: ["#e02a55", "#ffa63a", "#ff6b6b"],
    Purple: ["#7c3aed", "#ec4899", "#c084fc"],
    Ocean: ["#2563eb", "#06b6d4", "#38bdf8"],
    Forest: ["#10b981", "#84cc16", "#34d399"],
    Gold: ["#d97706", "#facc15", "#fbbf24"],
    Rose: ["#e11d48", "#fb7185", "#fb7185"],
    Ice: ["#0ea5e9", "#7dd3fc", "#38bdf8"],
    Neon: ["#d946ef", "#22d3ee", "#e879f9"],
    Sunset: ["#f97316", "#9333ea", "#fb923c"],
    Matcha: ["#65a30d", "#bef264", "#84cc16"],
    Coffee: ["#78350f", "#d6a57a", "#c08457"],
    Graphite: ["#64748b", "#cbd5e1", "#94a3b8"],
  };
  const root = document.documentElement;
  const savedMode = localStorage.getItem("browso_site_mode") || "dark";
  const savedStyle = localStorage.getItem("browso_site_style") || "safari";
  const savedAccent = localStorage.getItem("browso_site_accent") || "Ocean";

  function apply(mode, style, accent) {
    root.setAttribute("data-mode", mode);
    root.setAttribute("data-style", style);
    const cols = ACCENTS[accent] || ACCENTS.Ocean;
    root.style.setProperty("--accent", cols[0]);
    root.style.setProperty("--accent-b", cols[1]);
    if (mode === "light" || mode === "sepia") {
      root.style.setProperty("--accent-ink", cols[0]);
    } else if (mode === "nordic") {
      root.style.setProperty("--accent-ink", "#88c0d0");
    } else {
      root.style.setProperty("--accent-ink", cols[2]);
    }
    localStorage.setItem("browso_site_mode", mode);
    localStorage.setItem("browso_site_style", style);
    localStorage.setItem("browso_site_accent", accent);
  }

  apply(savedMode, savedStyle, savedAccent);

  document.addEventListener("DOMContentLoaded", () => {
    let mode = savedMode, style = savedStyle, accent = savedAccent;

    // Sync active buttons if the Theme Studio exists on the page
    const syncUi = () => {
      document.querySelectorAll("[data-mode]").forEach(b => b.classList.toggle("active", b.dataset.mode === mode));
      document.querySelectorAll("[data-style]").forEach(b => b.classList.toggle("active", b.dataset.style === style));
      document.querySelectorAll("[data-accent]").forEach(b => b.classList.toggle("active", b.dataset.accent === accent));
    };
    syncUi();

    document.querySelectorAll("[data-mode]").forEach(b => b.addEventListener("click", () => {
      mode = b.dataset.mode; apply(mode, style, accent); syncUi();
    }));
    document.querySelectorAll("[data-style]").forEach(b => b.addEventListener("click", () => {
      style = b.dataset.style; apply(mode, style, accent); syncUi();
    }));
    document.querySelectorAll("[data-accent]").forEach(b => b.addEventListener("click", () => {
      accent = b.dataset.accent; apply(mode, style, accent); syncUi();
    }));

    // Scroll reveal
    const io = new IntersectionObserver(entries => {
      entries.forEach(e => { if (e.isIntersecting) e.target.classList.add("visible"); });
    }, { threshold: 0.08 });
    document.querySelectorAll(".reveal").forEach(el => io.observe(el));
  });
})();
