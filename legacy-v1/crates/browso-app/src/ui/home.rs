//! Apple (Safari) × Madify Hybrid New Tab Page (`browso://home`):
//! - Serene frosted clock + warm greeting (Apple Lock Screen × Madify dusk sky)
//! - Centered glass pill search field with subtle accent focus ring
//! - Clean squircle frosted shortcut tiles with crisp color badges
//! - Minimal bottom bar: `Ember Tab` pill (left) + `Customize` pill (right)

use browso_core::model::Settings;

use crate::ui::theme::{normalize_color_mode, ThemePalette, COLOR_MODES};

pub struct SpeedDialItem {
    pub label: &'static str,
    pub badge: &'static str,
    pub color: &'static str,
    pub url: &'static str,
}

pub const DEFAULT_SPEED_DIAL: &[SpeedDialItem] = &[
    SpeedDialItem { label: "Google", badge: "G", color: "#3b82f6", url: "https://www.google.com" },
    SpeedDialItem { label: "YouTube", badge: "▶", color: "#ef4444", url: "https://www.youtube.com" },
    SpeedDialItem { label: "GitHub", badge: "GH", color: "#6366f1", url: "https://github.com" },
    SpeedDialItem { label: "Wikipedia", badge: "W", color: "#10b981", url: "https://www.wikipedia.org" },
    SpeedDialItem { label: "Downloads", badge: "↓", color: "#f59e0b", url: "browso://downloads" },
    SpeedDialItem { label: "Media", badge: "♪", color: "#06b6d4", url: "browso://player" },
    SpeedDialItem { label: "Notes", badge: "✎", color: "#ec4899", url: "browso://notes" },
    SpeedDialItem { label: "Settings", badge: "⚙", color: "#64748b", url: "browso://settings" },
];

pub fn render_home_html(settings: &Settings, active_downloads: usize, ipc_token: &str) -> String {
    render_home_html_with_wallpaper(settings, active_downloads, ipc_token, None)
}

pub fn render_home_html_with_wallpaper(
    settings: &Settings,
    active_downloads: usize,
    ipc_token: &str,
    wallpaper_url: Option<&str>,
) -> String {
    let palette = ThemePalette::from_settings(settings);
    let css_vars = palette.css_vars();
    let token_json = serde_json::to_string(ipc_token).unwrap_or_else(|_| "\"\"".into());

    let mut tiles = String::new();
    for item in DEFAULT_SPEED_DIAL {
        tiles.push_str(&format!(
            "<button class='tile' data-url='{}'>\
               <span class='tile-squircle'><span class='tile-badge' style='background:{}'>{}</span></span>\
               <span class='tile-label'>{}</span>\
             </button>",
            item.url, item.color, item.badge, item.label
        ));
    }

    let dl_pill = if active_downloads > 0 {
        format!("{active_downloads} active download(s)")
    } else {
        "Downloads".to_string()
    };

    let active_mode = normalize_color_mode(&settings.color_mode);
    let drop_svg = "<svg class='drop-ico' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'><path d='M12 2.7l5.7 5.7a8 8 0 1 1-11.4 0L12 2.7z'/><path d='M12 10.5c1.5 1.8 2.2 3.2 2.2 4.3a2.2 2.2 0 1 1-4.4 0c0-1.1.7-2.5 2.2-4.3z'/></svg>";
    let mut theme_items = String::new();
    for (id, label) in COLOR_MODES {
        let act = if *id == active_mode { " active" } else { "" };
        theme_items.push_str(&format!(
            "<button type='button' class='theme-opt{act}' data-mode='{id}'>{drop_svg}<span>{label}</span></button>"
        ));
    }

    // Apple serenity × Madify warm dusk horizon glow
    let bg_extra = if settings.wallpaper_mode == "image" {
        if let Some(wp) = wallpaper_url {
            let scrim = if palette.is_light {
                "linear-gradient(rgba(246,245,249,0.52), rgba(246,245,249,0.68))"
            } else {
                "linear-gradient(rgba(21,19,29,0.48), rgba(21,19,29,0.72))"
            };
            let esc_wp = wp.replace('\'', "%27");
            format!("background-image:{scrim},url('{esc_wp}');background-size:cover;background-position:center;background-attachment:fixed;")
        } else {
            String::new()
        }
    } else if settings.wallpaper_mode == "minimal" {
        String::new()
    } else if active_mode == "sepia" {
        "background-image:radial-gradient(ellipse 85% 55% at 22% 5%, rgba(180,130,70,0.16), transparent 65%), radial-gradient(ellipse 75% 55% at 85% 95%, rgba(160,100,50,0.12), transparent 62%);".to_string()
    } else if active_mode == "nordic" {
        "background-image:radial-gradient(ellipse 85% 55% at 20% 0%, rgba(136,192,208,0.16), transparent 65%), radial-gradient(ellipse 75% 55% at 85% 100%, rgba(94,129,172,0.18), transparent 62%);".to_string()
    } else if palette.is_light {
        "background-image:radial-gradient(ellipse 90% 55% at 20% 0%, rgba(59,130,246,0.12), transparent 65%), radial-gradient(ellipse 75% 55% at 88% 100%, rgba(236,72,153,0.10), transparent 65%), radial-gradient(ellipse 60% 45% at 50% 100%, rgba(249,115,22,0.09), transparent 60%);".to_string()
    } else {
        "background-image:radial-gradient(ellipse 85% 55% at 22% 5%, rgba(123,60,255,0.22), transparent 65%), radial-gradient(ellipse 75% 50% at 82% 95%, rgba(224,42,85,0.20), transparent 62%), radial-gradient(ellipse 60% 40% at 52% 105%, rgba(255,166,58,0.18), transparent 58%);".to_string()
    };

    let tile_bg = if palette.is_light { "rgba(255,255,255,0.68)" } else { "rgba(255,255,255,0.07)" };
    let tile_hover = if palette.is_light { "rgba(255,255,255,0.92)" } else { "rgba(255,255,255,0.13)" };
    let glass_shadow = if palette.is_light {
        "0 8px 24px rgba(29,29,31,0.08)"
    } else {
        "0 10px 30px rgba(0,0,0,0.32)"
    };

    format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'/><title>New Tab — Browso</title><style>\
        :root{{{css_vars}}}\
        *{{box-sizing:border-box;margin:0;padding:0}}\
        html,body{{height:100%;overflow:hidden}}\
        body{{background-color:var(--bg);{bg_extra}color:var(--text);font-family:'Segoe UI Variable','Segoe UI',system-ui,sans-serif;display:flex;flex-direction:column;justify-content:space-between}}\
        header{{display:flex;justify-content:space-between;align-items:center;gap:8px;padding:12px 20px;position:relative;z-index:20}}\
        .hdr-right{{display:flex;align-items:center;gap:6px}}\
        .top-link{{background:transparent;border:none;color:var(--text);opacity:.80;cursor:pointer;padding:6px 11px;border-radius:999px;font-size:12.5px;transition:background .15s,opacity .15s}}\
        .top-link:hover{{background:{tile_bg};opacity:1}}\
        .theme-dd{{position:relative}}\
        .theme-btn{{background:transparent;border:1px solid transparent;color:var(--text);opacity:.82;cursor:pointer;padding:6px 11px;border-radius:10px;font-size:13px;font-weight:500;display:inline-flex;align-items:center;gap:6px;transition:background .15s,border-color .15s,opacity .15s}}\
        .theme-btn:hover,.theme-dd.open .theme-btn{{background:{tile_bg};border-color:var(--border);opacity:1}}\
        .drop-ico{{width:16px;height:16px;flex:0 0 16px}}\
        .chev{{width:13px;height:13px;opacity:.65}}\
        .theme-menu{{display:none;position:absolute;left:0;top:calc(100% + 6px);min-width:168px;background:var(--menu-bg);border:1px solid var(--border);border-radius:14px;padding:6px;box-shadow:0 14px 36px rgba(0,0,0,0.22);z-index:100}}\
        .theme-dd.open .theme-menu{{display:flex;flex-direction:column;gap:2px}}\
        .theme-opt{{width:100%;display:flex;align-items:center;gap:10px;padding:9px 12px;border:none;border-radius:9px;background:transparent;color:var(--text);font-size:13.5px;font-weight:450;cursor:pointer;text-align:left;transition:background .12s,color .12s}}\
        .theme-opt:hover{{background:var(--surface)}}\
        .theme-opt.active{{background:var(--active-bg);color:var(--active-text);font-weight:500}}\
        .center{{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;padding:0 20px 24px;gap:22px;min-height:0}}\
        .hero{{text-align:center;user-select:none}}\
        .clock{{font-size:66px;font-weight:600;letter-spacing:-0.03em;line-height:1.02}}\
        .greeting{{margin-top:6px;font-size:13.5px;color:var(--muted);letter-spacing:0.01em}}\
        .search-form{{width:100%;max-width:560px;position:relative}}\
        .search-box{{position:relative;z-index:1;width:100%;height:48px;padding:0 54px 0 46px;border-radius:999px;border:1px solid var(--border);background:var(--panel);backdrop-filter:blur(16px);color:var(--text);font-size:14.5px;outline:none;box-shadow:{glass_shadow};transition:border-color .15s,box-shadow .15s}}\
        .search-box:focus{{border-color:var(--accent);box-shadow:0 0 0 3px rgba(37,99,235,0.20),{glass_shadow}}}\
        .search-box::placeholder{{color:var(--muted)}}\
        .search-icon{{position:absolute;left:18px;top:50%;transform:translateY(-50%);width:17px;height:17px;color:var(--muted);pointer-events:none;z-index:3}}\
        .go-btn{{position:absolute;right:6px;top:50%;transform:translateY(-50%);width:36px;height:36px;border-radius:50%;border:none;background:var(--accent-grad);color:#fff;cursor:pointer;display:flex;align-items:center;justify-content:center;font-size:15px;z-index:3}}\
        .grid{{display:grid;grid-template-columns:repeat(4,92px);gap:14px 12px;justify-content:center;margin-top:4px}}\
        .tile{{background:transparent;border:none;color:var(--text);display:flex;flex-direction:column;align-items:center;gap:8px;padding:6px;border-radius:16px;cursor:pointer;transition:transform .14s}}\
        .tile:hover{{transform:translateY(-2px)}}\
        .tile:hover .tile-squircle{{background:{tile_hover}}}\
        .tile-squircle{{width:56px;height:56px;border-radius:16px;background:{tile_bg};border:1px solid var(--border);backdrop-filter:blur(12px);display:flex;align-items:center;justify-content:center;box-shadow:0 4px 14px rgba(0,0,0,0.16);transition:background .14s}}\
        .tile-badge{{width:30px;height:30px;border-radius:9px;display:flex;align-items:center;justify-content:center;color:#fff;font-weight:700;font-size:12px}}\
        .tile-label{{font-size:12px;color:var(--text);opacity:.88;white-space:nowrap}}\
        footer{{display:flex;justify-content:space-between;align-items:center;padding:12px 20px 16px;gap:12px}}\
        .glass-pill{{background:var(--panel);border:1px solid var(--border);backdrop-filter:blur(14px);color:var(--text);border-radius:999px;padding:7px 14px;font-size:12px;font-weight:500;cursor:pointer;box-shadow:0 4px 14px rgba(0,0,0,0.18);display:inline-flex;align-items:center;gap:7px;transition:background .14s}}\
        .glass-pill:hover{{background:{tile_hover}}}\
        .dot{{width:8px;height:8px;border-radius:50%;background:var(--accent-grad)}}\
        .dot-ember{{width:8px;height:8px;border-radius:50%;background:linear-gradient(120deg,#e02a55,#ffa63a)}}\
        </style></head><body>\
        <header>\
          <div class='theme-dd' id='theme-dd'>\
            <button type='button' class='theme-btn' id='theme-toggle'>{drop_svg}<span>Theme</span><svg class='chev' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'><polyline points='6 9 12 15 18 9'/></svg></button>\
            <div class='theme-menu' id='theme-menu'>{theme_items}</div>\
          </div>\
          <div class='hdr-right'>\
            <button class='top-link' data-url='browso://bookmarks'>Bookmarks</button>\
            <button class='top-link' data-url='browso://history'>History</button>\
            <button class='top-link' data-url='browso://downloads'>{dl_pill}</button>\
            <button class='top-link' data-url='browso://passwords'>Passwords</button>\
            <button class='top-link' data-url='browso://extensions'>Extensions</button>\
          </div>\
        </header>\
        <main class='center'>\
          <div class='hero'>\
            <div class='clock' id='clock'>--:--</div>\
            <div class='greeting' id='greeting'>Welcome to Browso</div>\
          </div>\
          <form class='search-form' id='search-form'>\
            <input class='search-box' id='q' autocomplete='off' placeholder='Search the web or enter an address' />\
            <svg class='search-icon' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><circle cx='11' cy='11' r='7'/><line x1='20' y1='20' x2='16.5' y2='16.5'/></svg>\
            <button class='go-btn' type='submit' aria-label='Search'>→</button>\
          </form>\
          <div class='grid'>{tiles}</div>\
        </main>\
        <footer>\
          <button class='glass-pill' id='ember-btn'><span class='dot-ember'></span>Ember tab</button>\
          <button class='glass-pill' data-url='browso://settings'><span class='dot'></span>Customize Browso</button>\
        </footer>\
        <script>\
        const TOKEN={token_json};\
        function send(msg){{if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify(Object.assign({{token:TOKEN}},msg)));}}\
        function go(input){{send({{cmd:'navigate',input}});}}\
        document.getElementById('search-form').addEventListener('submit',(e)=>{{e.preventDefault();const v=document.getElementById('q').value.trim();if(v)go(v);}});\
        document.querySelectorAll('[data-url]').forEach(el=>el.addEventListener('click',()=>go(el.dataset.url)));\
        document.getElementById('ember-btn').addEventListener('click',()=>send({{cmd:'new_ember_tab'}}));\
        const dd=document.getElementById('theme-dd');\
        document.getElementById('theme-toggle').addEventListener('click',(e)=>{{e.stopPropagation();dd.classList.toggle('open');}});\
        document.addEventListener('click',()=>dd.classList.remove('open'));\
        document.querySelectorAll('.theme-opt').forEach(b=>b.addEventListener('click',(e)=>{{e.stopPropagation();dd.classList.remove('open');send({{cmd:'set_color_mode',mode:b.dataset.mode}});}}));\
        function tick(){{\
          const d=new Date();\
          const hh=String(d.getHours()).padStart(2,'0');\
          const mm=String(d.getMinutes()).padStart(2,'0');\
          document.getElementById('clock').textContent=hh+':'+mm;\
          const h=d.getHours();\
          const greet=h<12?'Good morning':(h<18?'Good afternoon':'Good evening');\
          const fmt=d.toLocaleDateString(undefined,{{weekday:'long',month:'long',day:'numeric'}});\
          document.getElementById('greeting').textContent=greet+' \\u00b7 '+fmt;\
        }}\
        tick();setInterval(tick,15000);\
        </script></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_home_page_with_token_and_shortcuts() {
        let s = Settings::default();
        let html = render_home_html(&s, 2, "tok-home");
        assert!(html.contains("tok-home"));
        assert!(html.contains("2 active download(s)"));
        assert!(html.contains("browso://settings"));
        assert!(html.contains("Search the web or enter an address"));
        assert!(html.contains("Customize Browso"));
        assert!(html.contains("Ember tab"));
    }
}
