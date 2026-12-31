//! Built-in categorized `browso://settings` page with live search filter,
//! Appearance (Dark/Light/AMOLED + 7 accent themes), General, Downloads,
//! Privacy, Performance, and Shortcuts sections wired via `ipc_token`-gated IPC.

use browso_core::model::Settings;

use crate::ui::theme::{normalize_color_mode, ThemePalette, ACCENT_PRESETS, COLOR_MODES};

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn render_settings_html(settings: &Settings, saved_banner: bool, ipc_token: &str) -> String {
    let palette = ThemePalette::from_settings(settings);
    let css_vars = palette.css_vars();
    let adblock_checked = if settings.adblock { "checked" } else { "" };
    let seg_checked = if settings.dl_segmentation_enabled { "checked" } else { "" };
    let bm_checked = if settings.show_bookmarks_bar { "checked" } else { "" };
    let restore_checked = if settings.restore_tabs { "checked" } else { "" };
    let dl_dir = html_escape(&settings.download_dir);
    let token_json = serde_json::to_string(ipc_token).unwrap_or_else(|_| "\"\"".into());

    let banner = if saved_banner {
        "<div class='banner'>Settings saved and applied live across Browso.</div>"
    } else {
        ""
    };

    let mut swatches = String::new();
    for preset in ACCENT_PRESETS {
        let active = if preset.id.eq_ignore_ascii_case(&settings.theme_accent) {
            " active"
        } else {
            ""
        };
        swatches.push_str(&format!(
            "<button type='button' class='swatch{active}' data-accent='{}'>\
               <span class='swatch-bar' style='background:linear-gradient(120deg,{},{})'></span>\
               <span>{}</span>\
             </button>",
            preset.id, preset.start_hex, preset.end_hex, preset.label
        ));
    }

    let active_mode = normalize_color_mode(&settings.color_mode);
    let active_mode_label = COLOR_MODES
        .iter()
        .find(|(id, _)| *id == active_mode)
        .map(|(_, l)| *l)
        .unwrap_or("Dark");
    let drop_svg = "<svg class='drop-ico' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'><path d='M12 2.7l5.7 5.7a8 8 0 1 1-11.4 0L12 2.7z'/><path d='M12 10.5c1.5 1.8 2.2 3.2 2.2 4.3a2.2 2.2 0 1 1-4.4 0c0-1.1.7-2.5 2.2-4.3z'/></svg>";
    let mut theme_opts = String::new();
    for (id, label) in COLOR_MODES {
        let act = if *id == active_mode { " active" } else { "" };
        theme_opts.push_str(&format!(
            "<button type='button' class='theme-opt{act}' data-mode='{id}'>{drop_svg}<span>{label}</span></button>"
        ));
    }
    let theme_dropdown = format!(
        "<div class='theme-dd' id='theme-dd'>\
           <button type='button' class='theme-trigger' id='theme-toggle'>{drop_svg}<span id='theme-lbl'>{active_mode_label}</span><svg class='chev' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'><polyline points='6 9 12 15 18 9'/></svg></button>\
           <div class='theme-menu'>{theme_opts}</div>\
         </div>"
    );

    let dns_custom = html_escape(&settings.dns_custom_url);
    let dns_opt = |id: &str, label: &str| {
        let sel = if settings.dns_mode.eq_ignore_ascii_case(id) {
            " selected"
        } else {
            ""
        };
        format!("<option value='{id}'{sel}>{label}</option>")
    };
    let dns_options = format!(
        "{}{}{}{}{}{}{}{}",
        dns_opt("system", "System (OS Default)"),
        dns_opt("google", "Google (8.8.8.8 DoH)"),
        dns_opt("cloudflare", "Cloudflare (1.1.1.1 DoH)"),
        dns_opt("quad9", "Quad9 (9.9.9.9 DoH — Malware Block)"),
        dns_opt("adguard", "AdGuard DNS (DoH — Ad Block)"),
        dns_opt("opendns", "OpenDNS (208.67.222.222 DoH)"),
        dns_opt("cleanbrowsing", "CleanBrowsing (Family Filter DoH)"),
        dns_opt("custom", "Custom DoH Server"),
    );

    let se_opt = |id: &str, label: &str| {
        let sel = if settings.search_engine.eq_ignore_ascii_case(id) {
            " selected"
        } else {
            ""
        };
        format!("<option value='{id}'{sel}>{label}</option>")
    };
    let search_options = format!(
        "{}{}{}{}",
        se_opt("google", "Google"),
        se_opt("duckduckgo", "DuckDuckGo"),
        se_opt("bing", "Bing"),
        se_opt("brave", "Brave Search"),
    );

    format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'/><title>Browso Settings</title><style>\
        :root{{{css_vars}}}\
        *{{box-sizing:border-box;margin:0;padding:0}}\
        body{{background:var(--bg);color:var(--text);font-family:'Segoe UI',system-ui,sans-serif;display:flex;min-height:100vh}}\
        aside{{width:250px;background:var(--panel);border-right:1px solid var(--border);padding:18px 14px;display:flex;flex-direction:column;gap:8px;position:sticky;top:0;height:100vh}}\
        .search{{width:100%;padding:9px 12px;border-radius:10px;border:1px solid var(--border);background:var(--bg);color:var(--text);font-size:13px;outline:none;margin-bottom:8px}}\
        .search:focus{{border-color:var(--accent)}}\
        .nav-group{{font-size:11px;text-transform:uppercase;letter-spacing:.06em;color:var(--muted);padding:10px 10px 4px}}\
        .nav-btn{{text-align:left;background:transparent;border:none;color:var(--text);padding:9px 12px;border-radius:10px;font-size:13px;cursor:pointer}}\
        .nav-btn:hover{{background:var(--surface)}}\
        .nav-btn.active{{background:var(--accent-grad);color:#fff;font-weight:600}}\
        main{{flex:1;padding:28px 36px 48px;max-width:860px}}\
        .page-hdr{{display:flex;align-items:flex-start;justify-content:space-between;gap:16px;margin-bottom:20px}}\
        h1{{font-size:24px;font-weight:600;margin-bottom:4px}}\
        .sub{{color:var(--muted);font-size:13px}}\
        .banner{{background:rgba(16,185,129,0.16);border:1px solid #10b981;color:#34d399;padding:10px 14px;border-radius:10px;margin-bottom:18px;font-size:13px}}\
        .section{{background:var(--panel);border:1px solid var(--border);border-radius:14px;padding:18px 20px;margin-bottom:16px}}\
        .section h2{{font-size:15px;font-weight:600;margin-bottom:14px}}\
        .row{{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:10px 0;border-top:1px solid var(--border)}}\
        .row:first-of-type{{border-top:none;padding-top:0}}\
        .lbl{{font-size:14px;font-weight:500}}\
        .hint{{font-size:12px;color:var(--muted);margin-top:2px}}\
        input[type=number],input[type=text],select{{background:var(--bg);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:8px 10px;font-size:13px;outline:none}}\
        input[type=text]{{width:300px}}\
        input[type=number]{{width:110px}}\
        input[type=checkbox]{{width:18px;height:18px;accent-color:var(--accent);cursor:pointer}}\
        .swatches{{display:grid;grid-template-columns:repeat(auto-fill,minmax(108px,1fr));gap:10px;margin-top:8px}}\
        .swatch{{background:var(--bg);border:2px solid var(--border);border-radius:12px;padding:8px;color:var(--text);font-size:12px;cursor:pointer;display:flex;flex-direction:column;gap:6px;align-items:center}}\
        .swatch.active{{border-color:var(--accent)}}\
        .swatch-bar{{width:100%;height:26px;border-radius:8px;display:block}}\
        .modes{{display:flex;gap:8px}}\
        .mode-btn{{background:var(--bg);border:1px solid var(--border);color:var(--text);padding:7px 14px;border-radius:8px;font-size:13px;cursor:pointer}}\
        .mode-btn.active{{background:var(--accent-grad);border-color:transparent;color:#fff;font-weight:600}}\
        .theme-dd{{position:relative}}\
        .theme-trigger{{background:var(--bg);border:1px solid var(--border);color:var(--text);padding:7px 12px;border-radius:10px;font-size:13px;font-weight:500;cursor:pointer;display:inline-flex;align-items:center;gap:8px;min-width:132px;justify-content:space-between}}\
        .theme-trigger:hover,.theme-dd.open .theme-trigger{{border-color:var(--accent)}}\
        .drop-ico{{width:16px;height:16px;flex:0 0 16px}}\
        .chev{{width:13px;height:13px;opacity:.65}}\
        .theme-menu{{display:none;position:absolute;right:0;top:calc(100% + 6px);min-width:168px;background:var(--menu-bg);border:1px solid var(--border);border-radius:14px;padding:6px;box-shadow:0 14px 36px rgba(0,0,0,0.24);z-index:100}}\
        .theme-dd.open .theme-menu{{display:flex;flex-direction:column;gap:2px}}\
        .theme-opt{{width:100%;display:flex;align-items:center;gap:10px;padding:9px 12px;border:none;border-radius:9px;background:transparent;color:var(--text);font-size:13.5px;cursor:pointer;text-align:left}}\
        .theme-opt:hover{{background:var(--surface)}}\
        .theme-opt.active{{background:var(--active-bg);color:var(--active-text);font-weight:500}}\
        .save-bar{{position:sticky;bottom:16px;display:flex;justify-content:flex-end;gap:10px;margin-top:20px;padding-top:12px;pointer-events:none}}\
        .save-bar .btn{{pointer-events:auto}}\
        .btn{{background:var(--accent-grad);color:#fff;border:none;border-radius:10px;padding:10px 20px;font-size:14px;font-weight:600;cursor:pointer;box-shadow:0 8px 20px rgba(0,0,0,0.25)}}\
        .kbd{{background:var(--surface);border:1px solid var(--border);border-radius:6px;padding:2px 7px;font-family:monospace;font-size:12px}}\
        </style></head><body>\
        <aside>\
          <input class='search' id='filter' placeholder='Search settings...' />\
          <div class='nav-group'>Everyday</div>\
          <button class='nav-btn active' data-sec='sec-general'>General</button>\
          <button class='nav-btn' data-sec='sec-appearance'>Appearance</button>\
          <button class='nav-btn' data-sec='sec-downloads'>Downloads</button>\
          <div class='nav-group'>Protection &amp; Speed</div>\
          <button class='nav-btn' data-sec='sec-privacy'>Privacy &amp; Adblock</button>\
          <button class='nav-btn' data-sec='sec-dns'>DNS (DoH)</button>\
          <button class='nav-btn' data-sec='sec-perf'>Performance</button>\
          <div class='nav-group'>More</div>\
          <button class='nav-btn' data-sec='sec-shortcuts'>Shortcuts &amp; About</button>\
        </aside>\
        <main>\
          <div class='page-hdr'>\
            <div><h1>Settings</h1>\
            <div class='sub'>Changes apply immediately across Browso and persist via Lane 1 storage.</div></div>\
            <button class='btn' type='button' id='save-btn'>Save &amp; Apply</button>\
          </div>\
          {banner}\
          <section class='section' id='sec-general'>\
            <h2>General</h2>\
            <div class='row'><div><div class='lbl'>Default Search Engine</div><div class='hint'>Used when address bar input is not a URL</div></div>\
              <select id='search_engine'>{search_options}</select></div>\
            <div class='row'><div><div class='lbl'>Show Bookmarks Bar</div><div class='hint'>Quick-access bar below the toolbar (Ctrl+Shift+B)</div></div>\
              <input id='show_bookmarks_bar' type='checkbox' {bm_checked}/></div>\
            <div class='row'><div><div class='lbl'>Restore Tabs on Startup</div><div class='hint'>Keep your previous session ready when Browso opens</div></div>\
              <input id='restore_tabs' type='checkbox' {restore_checked}/></div>\
          </section>\
          <section class='section' id='sec-appearance'>\
            <h2>Appearance</h2>\
            <div class='row'><div><div class='lbl'>Theme Mode</div><div class='hint'>Light, Sepia, Nordic, Dark, or Oled — applies live everywhere</div></div>\
              {theme_dropdown}</div>\
            <div class='row'><div><div class='lbl'>New Tab Wallpaper</div><div class='hint'>Choose a subtle gradient, solid minimal look, or your own image</div></div>\
              <div class='modes'>\
                <button class='mode-btn' type='button' id='pick-wp-btn'>Choose Image…</button>\
                <button class='mode-btn' type='button' id='clear-wp-btn'>Reset Gradient</button>\
              </div></div>\
            <div style='padding-top:12px'><div class='lbl'>Accent Theme (12 Presets)</div>\
              <div class='swatches'>{swatches}</div></div>\
          </section>\
          <section class='section' id='sec-downloads'>\
            <h2>IDM-Style Download Manager</h2>\
            <div class='row'><div><div class='lbl'>Download Directory</div><div class='hint'>Leave empty for default profile Downloads folder</div></div>\
              <input id='download_dir' type='text' value='{dl_dir}' placeholder='Default Downloads folder'/></div>\
            <div class='row'><div><div class='lbl'>Max Concurrent Downloads</div><div class='hint'>Simultaneous active jobs (1–16)</div></div>\
              <input id='dl_max_active' type='number' min='1' max='16' value='{}'/></div>\
            <div class='row'><div><div class='lbl'>Segments per Download</div><div class='hint'>Parallel HTTP Range streams per file (1–16)</div></div>\
              <input id='dl_segments_per_file' type='number' min='1' max='16' value='{}'/></div>\
            <div class='row'><div><div class='lbl'>Multi-Segment Acceleration</div><div class='hint'>Split Range-capable files across parallel WinHTTP connections</div></div>\
              <input id='dl_segmentation_enabled' type='checkbox' {seg_checked}/></div>\
            <div class='row'><div><div class='lbl'>Global Bandwidth Cap (KB/s)</div><div class='hint'>0 = unlimited; updates TokenBucket rate live</div></div>\
              <input id='dl_global_kbps' type='number' min='0' max='1000000' value='{}'/></div>\
          </section>\
          <section class='section' id='sec-privacy'>\
            <h2>Privacy &amp; Adblock</h2>\
            <div class='row'><div><div class='lbl'>Built-in EasyList / EasyPrivacy Blocker</div><div class='hint'>Blocks ads, trackers, popunders &amp; cryptominers natively. Add custom *.txt lists in your profile's <code>filters/</code> folder.</div></div>\
              <input id='adblock' type='checkbox' {adblock_checked}/></div>\
            <div class='row'><div><div class='lbl'>Reload Custom Filter Lists</div><div class='hint'>Recompile baseline + profile <code>filters/*.txt</code> rules off the UI thread</div></div>\
              <button class='mode-btn' type='button' id='reload-filters-btn'>Reload Filters</button></div>\
          </section>\
          <section class='section' id='sec-dns'>\
            <h2>Encrypted DNS (DoH)</h2>\
            <div class='row'><div><div class='lbl'>DNS Provider</div><div class='hint'>Uses DNS-over-HTTPS inside WebView2. Restart Browso to apply changes.</div></div>\
              <select id='dns_mode'>{dns_options}</select></div>\
            <div class='row'><div><div class='lbl'>Custom DoH URL</div><div class='hint'>Or type <code>dns:https://your-server/dns-query</code> in the address bar</div></div>\
              <input id='dns_custom_url' type='text' value='{dns_custom}' placeholder='https://your-server/dns-query'/></div>\
          </section>\
          <section class='section' id='sec-perf'>\
            <h2>Performance</h2>\
            <div class='row'><div><div class='lbl'>Background Tab Sleep (seconds)</div><div class='hint'>0 = never sleep inactive tabs</div></div>\
              <input id='tab_sleep_sec' type='number' min='0' max='86400' value='{}'/></div>\
          </section>\
          <section class='section' id='sec-shortcuts'>\
            <h2>Keyboard Shortcuts &amp; About</h2>\
            <div class='row'><div class='lbl'>Focus Address Bar</div><span class='kbd'>Ctrl+L / Ctrl+K / F6 / Alt+D</span></div>\
            <div class='row'><div class='lbl'>New Tab</div><span class='kbd'>Ctrl + T</span></div>\
            <div class='row'><div class='lbl'>Close Tab</div><span class='kbd'>Ctrl + W</span></div>\
            <div class='row'><div class='lbl'>Next / Previous Tab</div><span class='kbd'>Ctrl+Tab / Ctrl+Shift+Tab</span></div>\
            <div class='row'><div class='lbl'>Jump to Tab 1–9</div><span class='kbd'>Ctrl + 1..9</span></div>\
            <div class='row'><div class='lbl'>Reopen Closed Tab</div><span class='kbd'>Ctrl + Shift + T</span></div>\
            <div class='row'><div class='lbl'>Back / Forward / Home</div><span class='kbd'>Alt+← / Alt+→ / Alt+Home</span></div>\
            <div class='row'><div class='lbl'>Reload Page</div><span class='kbd'>F5 / Ctrl+R</span></div>\
            <div class='row'><div class='lbl'>Zoom In / Out / Reset</div><span class='kbd'>Ctrl++ / Ctrl+- / Ctrl+0</span></div>\
            <div class='row'><div class='lbl'>New Private Window</div><span class='kbd'>Ctrl + Shift + N</span></div>\
            <div class='row'><div class='lbl'>New Ember Tab (Auto-Burn)</div><span class='kbd'>Ctrl + Shift + E</span></div>\
            <div class='row'><div class='lbl'>Paste and Go</div><span class='kbd'>Ctrl + Shift + V</span></div>\
            <div class='row'><div class='lbl'>Bookmark This Page</div><span class='kbd'>Ctrl + D</span></div>\
            <div class='row'><div class='lbl'>History</div><span class='kbd'>Ctrl + H</span></div>\
            <div class='row'><div class='lbl'>Bookmarks Manager</div><span class='kbd'>Ctrl + Shift + O</span></div>\
            <div class='row'><div class='lbl'>Find in Page</div><span class='kbd'>Ctrl + F</span></div>\
            <div class='row'><div class='lbl'>Save Page</div><span class='kbd'>Ctrl + S</span></div>\
            <div class='row'><div class='lbl'>Translate Page</div><span class='kbd'>Alt + T</span></div>\
            <div class='row'><div class='lbl'>Full Screen (F11 / Esc to exit)</div><span class='kbd'>F11</span></div>\
            <div class='row'><div class='lbl'>Downloads Manager</div><span class='kbd'>Ctrl + J</span></div>\
            <div class='row'><div class='lbl'>Open Local Media Player</div><span class='kbd'>Ctrl + O</span></div>\
            <div class='row'><div class='lbl'>Toggle Bookmarks Bar</div><span class='kbd'>Ctrl + Shift + B</span></div>\
            <div class='row'><div class='lbl'>Settings</div><span class='kbd'>Ctrl + ,</span></div>\
            <div class='row'><div><div class='lbl'>Browso</div><div class='hint'>Version 1.0.0 · Native Win32 + WebView2 + WinHTTP Range Engine</div></div>\
              <button class='mode-btn' type='button' id='check-update-btn'>Check for Updates</button></div>\
          </section>\
        </main>\
        <script>\
        const TOKEN={token_json};\
        let selectedAccent={};\
        let selectedMode={};\
        document.querySelectorAll('.swatch').forEach(b=>b.addEventListener('click',()=>{{selectedAccent=b.dataset.accent;document.querySelectorAll('.swatch').forEach(x=>x.classList.remove('active'));b.classList.add('active');}}));\
        const dd=document.getElementById('theme-dd');\
        document.getElementById('theme-toggle').addEventListener('click',(e)=>{{e.stopPropagation();dd.classList.toggle('open');}});\
        document.addEventListener('click',()=>dd.classList.remove('open'));\
        document.querySelectorAll('.theme-opt').forEach(b=>b.addEventListener('click',(e)=>{{e.stopPropagation();selectedMode=b.dataset.mode;document.getElementById('theme-lbl').textContent=b.textContent.trim();document.querySelectorAll('.theme-opt').forEach(x=>x.classList.remove('active'));b.classList.add('active');dd.classList.remove('open');if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify({{token:TOKEN,cmd:'set_color_mode',mode:selectedMode}}));}}));\
        document.querySelectorAll('.nav-btn').forEach(b=>b.addEventListener('click',()=>{{document.querySelectorAll('.nav-btn').forEach(x=>x.classList.remove('active'));b.classList.add('active');const t=document.getElementById(b.dataset.sec);if(t)t.scrollIntoView({{behavior:'smooth'}});}}));\
        document.getElementById('filter').addEventListener('input',(e)=>{{const q=e.target.value.trim().toLowerCase();document.querySelectorAll('.section').forEach(sec=>{{sec.style.display=!q||sec.textContent.toLowerCase().includes(q)?'':'none';}});}});\
        document.getElementById('pick-wp-btn').addEventListener('click',()=>{{if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify({{token:TOKEN,cmd:'pick_wallpaper'}}));}});\
        document.getElementById('clear-wp-btn').addEventListener('click',()=>{{if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify({{token:TOKEN,cmd:'clear_wallpaper'}}));}});\
        document.getElementById('reload-filters-btn').addEventListener('click',()=>{{if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify({{token:TOKEN,cmd:'reload_filters'}}));}});\
        document.getElementById('check-update-btn').addEventListener('click',()=>{{if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify({{token:TOKEN,cmd:'trigger_update_check'}}));}});\
        document.getElementById('save-btn').addEventListener('click',()=>{{const payload={{token:TOKEN,cmd:'save_settings',adblock:document.getElementById('adblock').checked,dl_max_active:parseInt(document.getElementById('dl_max_active').value,10)||4,dl_segments_per_file:parseInt(document.getElementById('dl_segments_per_file').value,10)||8,dl_global_kbps:parseInt(document.getElementById('dl_global_kbps').value,10)||0,dl_segmentation_enabled:document.getElementById('dl_segmentation_enabled').checked,download_dir:document.getElementById('download_dir').value.trim(),theme_accent:selectedAccent,color_mode:selectedMode,search_engine:document.getElementById('search_engine').value,show_bookmarks_bar:document.getElementById('show_bookmarks_bar').checked,tab_sleep_sec:parseInt(document.getElementById('tab_sleep_sec').value,10)||0,restore_tabs:document.getElementById('restore_tabs').checked,dns_mode:document.getElementById('dns_mode').value,dns_custom_url:document.getElementById('dns_custom_url').value.trim()}};if(window.chrome&&window.chrome.webview)window.chrome.webview.postMessage(JSON.stringify(payload));}});\
        </script></body></html>",
        settings.dl_max_active,
        settings.dl_segments_per_file,
        settings.dl_global_kbps,
        settings.tab_sleep_sec,
        serde_json::to_string(&settings.theme_accent).unwrap_or_else(|_| "\"ocean\"".into()),
        serde_json::to_string(active_mode).unwrap_or_else(|_| "\"dark\"".into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_categorized_settings_with_themes_and_token() {
        let s = Settings {
            adblock: false,
            dl_max_active: 6,
            dl_segments_per_file: 12,
            dl_global_kbps: 2048,
            download_dir: r"D:\Downloads".into(),
            theme_accent: "aurora".into(),
            color_mode: "amoled".into(),
            ..Settings::default()
        };
        let html = render_settings_html(&s, true, "sec-tok-1");
        assert!(html.contains("Settings saved and applied live"));
        assert!(html.contains("sec-tok-1"));
        assert!(html.contains("data-accent='aurora'"));
        assert!(html.contains("data-mode='oled'"));
        assert!(html.contains("data-mode='sepia'"));
        assert!(html.contains("data-mode='nordic'"));
        assert!(html.contains("data-mode='light'"));
        assert!(html.contains("D:\\Downloads"));
    }
}
