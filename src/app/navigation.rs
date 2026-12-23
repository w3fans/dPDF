//! Keyboard scrolling, clickable PDF links and returning from a followed link.
use super::*;
use crate::document::{LinkTarget, PageLink};

const LINE: f32 = 60.0;
/// Pointer travel below this many logical pixels still counts as a click.
const CLICK: f32 = 4.0;
const HISTORY: usize = 100;

#[derive(Default)]
pub(super) struct Navigation {
    /// Links by document page. An empty list marks a pending or link-free page.
    links: HashMap<(DocumentId, usize), Vec<PageLink>>,
    visited: Vec<(DocumentId, usize, Option<ViewportAnchor>)>,
}

impl Navigation {
    pub(super) fn forget_document(&mut self, id: DocumentId) {
        self.links.retain(|(document, _), _| *document != id);
        self.visited.retain(|(document, _, _)| *document != id);
    }

    pub(super) fn loaded(&mut self, id: DocumentId, page: usize, links: Vec<PageLink>) {
        // The document may have closed while the worker read its page.
        if let Some(entry) = self.links.get_mut(&(id, page)) {
            *entry = links;
        }
    }

    #[cfg(test)]
    fn at(&self, id: DocumentId, page: usize, point: (f32, f32)) -> Option<&LinkTarget> {
        target_at(self.links.get(&(id, page))?, point, 0)
    }
}

/// `point` is normalized to the page as shown, after `rotation` quarter turns.
fn target_at(links: &[PageLink], point: (f32, f32), rotation: u8) -> Option<&LinkTarget> {
    let point = NormalizedRect {
        x: point.0,
        y: point.1,
        width: 0.0,
        height: 0.0,
    }
    .rotated((4 - rotation % 4) % 4);
    // Later annotations are drawn above earlier ones.
    links
        .iter()
        .rev()
        .find(|link| {
            let bounds = link.bounds;
            (bounds.x..=bounds.x + bounds.width).contains(&point.x)
                && (bounds.y..=bounds.y + bounds.height).contains(&point.y)
        })
        .map(|link| &link.target)
}

/// A PDF chooses this text, so pass only ordinary web and mail addresses on.
fn external_address(url: &str) -> Option<&str> {
    let url = url.trim();
    let (scheme, rest) = url.split_once(':')?;
    let allowed = match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => rest.strip_prefix("//").is_some_and(|host| !host.is_empty()),
        "mailto" => !rest.is_empty(),
        _ => false,
    };
    (allowed
        && url.len() <= 8192
        && !url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '<' | '>')))
    .then_some(url)
}

impl Application {
    /// Loaded links of a page in the active document.
    pub(super) fn link_count(&self, page: usize) -> usize {
        self.tabs
            .get(self.active)
            .and_then(|tab| self.navigation.links.get(&(tab.info.id, page)))
            .map_or(0, Vec::len)
    }

    pub(super) fn request_links(&mut self) {
        let Some(id) = self.tabs.get(self.active).map(|tab| tab.info.id) else {
            return;
        };
        for &page in &self.render_window {
            // Try again on a later tick when the worker queue is full.
            if !self.navigation.links.contains_key(&(id, page))
                && self
                    .worker
                    .commands
                    .try_send(Command::Links(id, page))
                    .is_ok()
            {
                self.navigation.links.insert((id, page), Vec::new());
            }
        }
    }

    fn link_at(&self, page: usize, point: (f32, f32)) -> Option<LinkTarget> {
        let tab = self.tabs.get(self.active)?;
        let links = self.navigation.links.get(&(tab.info.id, page))?;
        target_at(links, point, tab.view.rotation).cloned()
    }

    pub(super) fn hover_link(&self, ui: &Workspace, page: usize, point: (f32, f32)) {
        ui.set_link_hover(self.link_at(page, point).is_some());
    }

    /// Follow a link when the pointer was released where it was pressed.
    pub(super) fn click_link(
        &mut self,
        ui: &Workspace,
        page: usize,
        start: (f32, f32),
        end: (f32, f32),
    ) -> bool {
        let Some(placement) = self.layout.as_ref().and_then(|l| l.placement(page)) else {
            return false;
        };
        if (end.0 - start.0).abs() * placement.width > CLICK
            || (end.1 - start.1).abs() * placement.height > CLICK
        {
            return false;
        }
        let Some(target) = self.link_at(page, start) else {
            return false;
        };
        self.clear_selection(ui);
        match target {
            LinkTarget::Page(page) => {
                self.remember_position(ui);
                self.go_to(ui, page);
                ui.set_status(format!("Page {} — Alt+Left returns to the link", page + 1).into());
            }
            LinkTarget::Url(url) => open_external(ui, &url),
        }
        true
    }

    fn remember_position(&mut self, ui: &Workspace) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let anchor = self.layout.as_ref().and_then(|layout| {
            layout.viewport_anchor(
                (ui.get_viewport_width(), ui.get_viewport_height()),
                (ui.get_scroll_x(), ui.get_scroll_y()),
            )
        });
        let visited = &mut self.navigation.visited;
        if visited.len() == HISTORY {
            visited.remove(0);
        }
        visited.push((tab.info.id, tab.view.page, anchor));
    }

    fn go_back(&mut self, ui: &Workspace) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = tab.info.id;
        let visited = &mut self.navigation.visited;
        let Some(index) = visited.iter().rposition(|(document, _, _)| *document == id) else {
            return;
        };
        let (_, page, anchor) = visited.remove(index);
        tab.view.page = page;
        self.relayout_at_anchor(ui, anchor);
        self.request_visible(ui);
    }

    /// Returns whether the page moved, so callers can turn the page at an edge.
    fn scroll_by(&mut self, ui: &Workspace, right: f32, down: f32) -> bool {
        let before = (ui.get_scroll_x(), ui.get_scroll_y());
        let limit = |canvas: f32, viewport: f32| (viewport - canvas).min(0.0);
        let x =
            (before.0 - right).clamp(limit(ui.get_canvas_width(), ui.get_viewport_width()), 0.0);
        let y =
            (before.1 - down).clamp(limit(ui.get_canvas_height(), ui.get_viewport_height()), 0.0);
        if (x - before.0).abs() < 0.5 && (y - before.1).abs() < 0.5 {
            return false;
        }
        ui.set_scroll_x(x);
        ui.set_scroll_y(y);
        self.remember_resize_anchor(ui);
        true
    }

    /// Handle a reading key. Paged views turn the page once it is fully read.
    pub(super) fn reading_key(&mut self, ui: &Workspace, action: &str) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let last = tab.info.pages.len().saturating_sub(1);
        let paged = tab.view.mode != ViewMode::Continuous;
        let step = if tab.view.mode == ViewMode::Facing {
            2
        } else {
            1
        };
        let page = tab.view.page;
        let can_advance = paged && page / step < last / step;
        let screen = (ui.get_viewport_height() * 0.9).max(LINE);
        match action {
            "first-page" => self.go_to(ui, 0),
            "last-page" => {
                self.go_to(ui, last);
                let bottom = ui.get_canvas_height();
                self.scroll_by(ui, 0.0, bottom);
            }
            "line-up" => {
                self.scroll_by(ui, 0.0, -LINE);
            }
            "line-down" => {
                self.scroll_by(ui, 0.0, LINE);
            }
            "screen-down" => {
                if !self.scroll_by(ui, 0.0, screen) && can_advance {
                    self.navigate(ui, 1);
                }
            }
            "screen-up" => {
                if !self.scroll_by(ui, 0.0, -screen) && paged && page > 0 {
                    self.navigate(ui, -1);
                    let bottom = ui.get_canvas_height();
                    self.scroll_by(ui, 0.0, bottom);
                }
            }
            "left" | "right" => {
                let direction = if action == "left" { -1 } else { 1 };
                if ui.get_canvas_width() > ui.get_viewport_width() + 1.0 {
                    self.scroll_by(ui, direction as f32 * LINE, 0.0);
                } else if (direction < 0 && page > 0) || (direction > 0 && page + step <= last) {
                    self.navigate(ui, direction);
                }
            }
            "back" => self.go_back(ui),
            _ => {}
        }
    }
}

fn open_external(ui: &Workspace, url: &str) {
    let Some(url) = external_address(url).map(str::to_owned) else {
        ui.set_status("This link does not open a web page or email address".into());
        return;
    };
    ui.set_status(format!("Opening {url}").into());
    let weak = ui.as_weak();
    // The desktop opener can wait for the browser to start.
    std::thread::spawn(move || {
        if let Err(error) = platform::open_url(&url) {
            let _ = weak.upgrade_in_event_loop(move |window| {
                window.set_status(format!("Cannot open {url}: {error:#}").into());
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(x: f32, y: f32, target: LinkTarget) -> PageLink {
        PageLink {
            bounds: NormalizedRect {
                x,
                y,
                width: 0.2,
                height: 0.1,
            },
            target,
        }
    }

    #[test]
    fn only_web_and_mail_addresses_leave_the_reader() {
        for url in [
            "https://example.invalid/a?b=c#d",
            "HTTP://example.invalid",
            " mailto:someone@example.invalid ",
        ] {
            assert_eq!(external_address(url), Some(url.trim()));
        }
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "smb://host/share",
            "https:",
            "https://",
            "mailto:",
            "C:\\Windows\\notepad.exe",
            "https://example.invalid/a b",
            "https://example.invalid/\n--flag",
            "--help",
            "",
        ] {
            assert_eq!(external_address(url), None, "{url}");
        }
    }

    #[test]
    fn links_follow_view_rotation_and_prefer_the_topmost_annotation() {
        let links = [
            link(0.1, 0.1, LinkTarget::Page(1)),
            link(0.2, 0.1, LinkTarget::Page(2)),
        ];
        assert_eq!(
            target_at(&links, (0.15, 0.15), 0),
            Some(&LinkTarget::Page(1))
        );
        assert_eq!(
            target_at(&links, (0.25, 0.15), 0),
            Some(&LinkTarget::Page(2))
        );
        assert_eq!(target_at(&links, (0.5, 0.5), 0), None);
        for rotation in 1..4 {
            let shown = links[0].bounds.rotated(rotation);
            let center = (shown.x + shown.width * 0.25, shown.y + shown.height * 0.25);
            assert!(target_at(&links, center, rotation).is_some(), "{rotation}");
        }
    }

    #[test]
    fn late_links_of_a_closed_document_are_ignored() {
        let mut navigation = Navigation::default();
        navigation.links.insert((1, 0), Vec::new());
        navigation.loaded(1, 0, vec![link(0.0, 0.0, LinkTarget::Page(3))]);
        assert_eq!(navigation.at(1, 0, (0.1, 0.05)), Some(&LinkTarget::Page(3)));
        navigation.forget_document(1);
        navigation.loaded(1, 0, vec![link(0.0, 0.0, LinkTarget::Page(3))]);
        assert_eq!(navigation.at(1, 0, (0.1, 0.05)), None);
    }
}
