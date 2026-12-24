//! Select page text by dragging, double-clicking a word or taking a whole page.
use super::*;
use crate::text_selection::PageText;

const COPY_HINT: &str = " — Ctrl+C to copy";

/// The page whose characters are loaded, or requested while `text` is empty.
pub(super) struct LoadedText {
    document: DocumentId,
    page: usize,
    text: Option<PageText>,
}

#[derive(Clone, Copy)]
pub(super) enum Extent {
    /// Points on the page as rendered, before view rotation.
    Drag((f32, f32), (f32, f32)),
    Word((f32, f32)),
    Page,
}

pub(super) struct TextSelection {
    pub(super) document: DocumentId,
    page: usize,
    extent: Extent,
    complete: bool,
    highlights: Vec<NormalizedRect>,
}

impl Application {
    pub(super) fn forget_page_text(&mut self, id: DocumentId) {
        if self.page_text.as_ref().is_some_and(|t| t.document == id) {
            self.page_text = None;
        }
    }

    pub(super) fn clear_selection(&mut self, ui: &Workspace) {
        self.selection = None;
        self.selected_text.clear();
        self.selection_ready = false;
        self.copy_when_ready = false;
        ui.set_text_selected(false);
        if ui.get_status().ends_with(COPY_HINT) {
            ui.set_status(Default::default());
        }
        ui.set_selection_markers(ModelRc::default());
    }

    pub(super) fn refresh_selection(&self, ui: &Workspace) {
        let markers = (|| {
            let selection = self.selection.as_ref()?;
            let tab = self.tabs.get(self.active)?;
            if tab.info.id != selection.document {
                return None;
            }
            let placement = self.layout.as_ref()?.placement(selection.page)?;
            let marker = |bounds: &NormalizedRect| {
                let rect = bounds.rotated(tab.view.rotation);
                SearchMarker {
                    px: placement.x + rect.x * placement.width,
                    py: placement.y + rect.y * placement.height,
                    pw: rect.width * placement.width,
                    ph: rect.height * placement.height,
                    active: true,
                }
            };
            Some(selection.highlights.iter().map(marker).collect::<Vec<_>>())
        })();
        ui.set_selection_markers(ModelRc::new(VecModel::from(markers.unwrap_or_default())));
    }

    pub(super) fn select_text(
        &mut self,
        ui: &Workspace,
        page: usize,
        start: (f32, f32),
        end: (f32, f32),
        complete: bool,
    ) {
        if start == end && complete {
            // A plain click only clears the selection.
            self.clear_selection(ui);
            return;
        }
        self.select(ui, page, Extent::Drag(start, end), complete);
    }

    pub(super) fn select_word(&mut self, ui: &Workspace, page: usize, point: (f32, f32)) {
        if self.pending_mark.is_none() && !(ui.get_review_visible() && ui.get_review_tool() > 0) {
            self.select(ui, page, Extent::Word(point), true);
        }
    }

    pub(super) fn select_page(&mut self, ui: &Workspace) {
        if let Some(page) = self.tabs.get(self.active).map(|tab| tab.view.page) {
            self.select(ui, page, Extent::Page, true);
        }
    }

    /// `extent` holds points on the page as shown, after view rotation.
    fn select(&mut self, ui: &Workspace, page: usize, extent: Extent, complete: bool) {
        self.clear_selection(ui);
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let turns = (4 - tab.view.rotation % 4) % 4;
        let native = |(x, y): (f32, f32)| {
            let point = NormalizedRect {
                x: x.clamp(0.0, 1.0),
                y: y.clamp(0.0, 1.0),
                width: 0.0,
                height: 0.0,
            }
            .rotated(turns);
            (point.x, point.y)
        };
        let extent = match extent {
            Extent::Drag(start, end) => Extent::Drag(native(start), native(end)),
            Extent::Word(point) => Extent::Word(native(point)),
            Extent::Page => Extent::Page,
        };
        let finite = match extent {
            Extent::Drag(a, b) => [a.0, a.1, b.0, b.1].iter().all(|x| x.is_finite()),
            Extent::Word(a) => a.0.is_finite() && a.1.is_finite(),
            Extent::Page => true,
        };
        let id = tab.info.id;
        if page >= tab.info.pages.len() || !finite {
            return;
        }
        if !self
            .page_text
            .as_ref()
            .is_some_and(|loaded| loaded.document == id && loaded.page == page)
        {
            let request = Command::PageText(id, page);
            // While dragging, a full queue only means trying again on the next move.
            let sent = if complete {
                self.command(ui, request)
            } else {
                self.worker.commands.try_send(request).is_ok()
            };
            if !sent {
                return;
            }
            self.page_text = Some(LoadedText {
                document: id,
                page,
                text: None,
            });
        }
        self.selection = Some(TextSelection {
            document: id,
            page,
            extent,
            complete,
            highlights: Vec::new(),
        });
        self.resolve_selection(ui);
    }

    pub(super) fn page_text_loaded(
        &mut self,
        ui: &Workspace,
        id: DocumentId,
        page: usize,
        text: Result<PageText, String>,
    ) {
        // Another page or a closed document may have replaced this request.
        let Some(loaded) = self
            .page_text
            .as_mut()
            .filter(|loaded| loaded.document == id && loaded.page == page)
        else {
            return;
        };
        match text {
            Ok(text) => {
                loaded.text = Some(text);
                self.resolve_selection(ui);
            }
            Err(message) => {
                self.page_text = None;
                if self.selection.is_some() {
                    self.clear_selection(ui);
                    ui.set_status(format!("Text selection failed: {message}").into());
                }
            }
        }
    }

    /// Apply the selection once its page text is loaded.
    fn resolve_selection(&mut self, ui: &Workspace) {
        let (Some(selection), Some(loaded)) = (&mut self.selection, &self.page_text) else {
            return;
        };
        let Some(text) = loaded
            .text
            .as_ref()
            .filter(|_| (loaded.document, loaded.page) == (selection.document, selection.page))
        else {
            return;
        };
        let range = match selection.extent {
            Extent::Drag(start, end) => text.between(start, end),
            Extent::Word(point) => text.word_at(point),
            Extent::Page => text.all(),
        };
        selection.highlights = text.highlights(range.clone());
        let complete = selection.complete;
        let word = matches!(selection.extent, Extent::Word(_));
        if complete {
            self.selected_text = text.text(range);
            self.selection_ready = true;
            let count = self.selected_text.chars().count();
            ui.set_text_selected(count > 0);
            if count > 0 {
                ui.set_status(format!("{count} characters selected{COPY_HINT}").into());
            } else if text.is_empty() {
                ui.set_status("This page has no selectable text".into());
            } else if !word {
                ui.set_status("No text selected".into());
            }
        }
        self.refresh_selection(ui);
        if complete && std::mem::take(&mut self.copy_when_ready) {
            self.copy_text(ui);
        }
    }
}
