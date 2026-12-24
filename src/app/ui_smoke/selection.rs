//! Text selection by drag, double-click and Ctrl+A in a real window.
use super::*;
use anyhow::ensure;
use slint::platform::{PointerEventButton, WindowEvent};

impl SmokeCheck {
    pub(super) fn selection_advance(&mut self, app: &mut Application, ui: &Workspace) {
        if let Err(error) = self.selection_step(app, ui) {
            self.failure = Some(format!("Selection stage {}: {error:#}", self.stage));
            let _ = slint::quit_event_loop();
        }
    }

    /// The fixture sets 20 pt Courier (12 pt per character) from x=60 on a 600x800 page.
    fn text_point(
        &mut self,
        app: &Application,
        ui: &Workspace,
        characters: f32,
        baseline: f32,
    ) -> anyhow::Result<slint::LogicalPosition> {
        let x = (60.0 + characters * 12.0) / 600.0;
        let y = (800.0 - baseline - 5.0) / 800.0;
        // The view is turned a quarter clockwise in the last stages.
        if app.tabs[app.active].view.rotation == 1 {
            return self.point_at(app, ui, 1.0 - y, x);
        }
        self.point_at(app, ui, x, y)
    }

    fn drag_text(
        &mut self,
        app: &Application,
        ui: &Workspace,
        from: (f32, f32),
        to: (f32, f32),
    ) -> anyhow::Result<()> {
        let button = PointerEventButton::Left;
        let position = self.text_point(app, ui, from.0, from.1)?;
        self.pending_pointer
            .push(WindowEvent::PointerPressed { position, button });
        let position = self.text_point(app, ui, to.0, to.1)?;
        self.pending_pointer
            .push(WindowEvent::PointerReleased { position, button });
        Ok(())
    }

    fn selection_step(&mut self, app: &mut Application, ui: &Workspace) -> anyhow::Result<()> {
        if app.tabs.get(app.active).is_none() {
            return Ok(());
        }
        self.order_ticks += 1;
        ensure!(
            self.order_ticks < 1500,
            "input had no effect: {} / {:?}",
            ui.get_status(),
            app.selected_text
        );
        let ready = app.pages.iter().any(|page| page.ready);
        let selected = app
            .selection_ready
            .then(|| app.selected_text.replace("\r\n", "\n"));
        let lines = ui.get_selection_markers().row_count();
        match (self.stage, selected.as_deref()) {
            (0, _) if ready => {
                let view = &mut app.tabs[app.active].view;
                view.mode = ViewMode::Single;
                view.zoom = Zoom::FitPage;
                // The page tiles only return on a later tick.
                app.relayout(ui, true);
            }
            (1, _) if ready => self.drag_text(app, ui, (6.0, 700.0), (6.0, 670.0))?,
            (2, Some(text)) => {
                ensure!(text == "beta gamma\nsecond", "Drag selected {text:?}");
                ensure!(lines == 2, "Drag highlighted {lines} lines");
                // Backwards and level: neither direction nor height may matter.
                self.drag_text(app, ui, (10.0, 700.0), (6.0, 700.0))?;
            }
            (3, Some("beta")) => {
                println!("selection: drags follow lines in both directions");
                let position = self.text_point(app, ui, 8.5, 670.0)?;
                let button = PointerEventButton::Left;
                for _ in 0..2 {
                    self.pending_pointer.extend([
                        WindowEvent::PointerPressed { position, button },
                        WindowEvent::PointerReleased { position, button },
                    ]);
                }
            }
            (4, Some("line")) => {
                ensure!(lines == 1, "Word highlighted {lines} lines");
                println!("selection: double-click selects a word");
                let position = self.text_point(app, ui, 30.0, 400.0)?;
                let button = PointerEventButton::Left;
                self.pending_pointer.extend([
                    WindowEvent::PointerPressed { position, button },
                    WindowEvent::PointerReleased { position, button },
                ]);
            }
            (5, None) if app.selection.is_none() && lines == 0 => {
                ensure!(ui.get_status().is_empty(), "Stale {:?}", ui.get_status());
                println!("selection: a click clears the selection");
                self.pending_key = Some((true, "a".into()));
            }
            (6, Some(text)) => {
                ensure!(
                    text.trim_end() == "alpha beta gamma\nsecond line",
                    "Ctrl+A selected {text:?}"
                );
                app.clear_selection(ui);
                app.tabs[app.active].view.rotation = 1;
                app.relayout(ui, true);
            }
            (7, None) if ready => self.drag_text(app, ui, (0.0, 700.0), (5.0, 700.0))?,
            (8, Some("alpha")) => {
                println!("selection: whole page and turned view select the same text");
                let _ = slint::quit_event_loop();
            }
            _ => return Ok(()),
        }
        self.order_ticks = 0;
        self.stage += 1;
        Ok(())
    }
}
