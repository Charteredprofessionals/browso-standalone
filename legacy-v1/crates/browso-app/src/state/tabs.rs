use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Normal,
    Private,
    Ember,
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub kind: TabKind,
    pub pinned: bool,
    pub group_id: Option<String>,
    pub created_at_ms: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Default)]
pub struct TabManager {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub closed_tabs: Vec<Tab>,
    next_id: u64,
}

impl TabManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_tab(&mut self, url: &str, kind: TabKind) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.tabs.push(Tab {
            id,
            url: url.to_string(),
            title: friendly_title_for_url(url),
            kind,
            pinned: false,
            group_id: None,
            created_at_ms: now_ms(),
        });
        self.active = self.tabs.len() - 1;
        id
    }

    pub fn navigate_active(&mut self, url: &str) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.url = url.to_string();
            t.title = friendly_title_for_url(url);
        }
    }

    pub fn close_tab(&mut self, idx: usize) -> Option<Tab> {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(idx);
        if removed.kind == TabKind::Normal {
            self.closed_tabs.push(removed.clone());
            if self.closed_tabs.len() > 25 {
                self.closed_tabs.remove(0);
            }
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        Some(removed)
    }

    pub fn reopen_closed_tab(&mut self) -> Option<String> {
        let mut tab = self.closed_tabs.pop()?;
        self.next_id += 1;
        tab.id = self.next_id;
        tab.created_at_ms = now_ms();
        let url = tab.url.clone();
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        Some(url)
    }

    pub fn burn_expired_ember_tabs(&mut self, current_ms: u64, burn_min: u32) -> usize {
        if burn_min == 0 {
            return 0;
        }
        let ttl_ms = u64::from(burn_min) * 60_000;
        let before = self.tabs.len();
        self.tabs
            .retain(|t| t.kind != TabKind::Ember || current_ms.saturating_sub(t.created_at_ms) < ttl_ms);
        if self.tabs.is_empty() {
            self.open_tab("browso://home", TabKind::Normal);
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        before.saturating_sub(self.tabs.len())
    }
}

pub fn friendly_title_for_url(url: &str) -> String {
    match url {
        "browso://home" | "about:blank" | "" => "New Tab".to_string(),
        "browso://settings" => "Settings".to_string(),
        "browso://downloads" => "Downloads".to_string(),
        "browso://bookmarks" => "Bookmarks".to_string(),
        "browso://history" => "History".to_string(),
        "browso://notes" => "Notes".to_string(),
        "browso://passwords" => "Passwords".to_string(),
        "browso://extensions" => "Extensions".to_string(),
        "browso://memory" => "Memory".to_string(),
        "browso://translate" => "Translate".to_string(),
        "browso://diagnostics" => "Diagnostics".to_string(),
        "browso://player" => "Media Player".to_string(),
        other if other.starts_with("browso://") => "New Tab".to_string(),
        other => other
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .filter(|s| !s.is_empty() && !s.ends_with(':'))
            .unwrap_or("New Tab")
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closes_and_reopens_normal_tabs_without_restoring_private_or_ember() {
        let mut tm = TabManager::new();
        tm.open_tab("browso://home", TabKind::Normal);
        tm.open_tab("https://example.com", TabKind::Normal);
        tm.open_tab("https://secret.example", TabKind::Ember);
        assert!(tm.close_tab(2).is_some());
        assert_eq!(tm.reopen_closed_tab(), None);
        assert!(tm.close_tab(1).is_some());
        assert_eq!(tm.reopen_closed_tab().as_deref(), Some("https://example.com"));
        assert_eq!(tm.tabs[tm.active].title, "example.com");
        assert_eq!(friendly_title_for_url("browso://settingsexample.com"), "New Tab");
    }
}
