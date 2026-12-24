//! Reading keys and link clicks dispatched to a real window.
use super::*;
use anyhow::ensure;
use slint::platform::{Key, PointerEventButton, WindowEvent};

impl SmokeCheck {
    pub(super) fn navigation_advance(&mut self, app: &mut Application, ui: &Workspace) {
        if let Err(error) = self.navigation_step(app, ui) {
            self.failure = Some(format!("Navigation stage {}: {error:#}", self.stage));
            let _ = slint::quit_event_loop();
        }
    }

    fn press(&mut self, modifier: Option<Key>, key: slint::SharedString) {
        let modifier = modifier.map(slint::SharedString::from);
        self.pending_pointer.extend(
            modifier
                .clone()
                .map(|text| WindowEvent::KeyPressed { text }),
        );
        self.pending_pointer
            .push(WindowEvent::KeyPressed { text: key.clone() });
        self.pending_pointer
            .push(WindowEvent::KeyReleased { text: key });
        self.pending_pointer
            .extend(modifier.map(|text| WindowEvent::KeyReleased { text }));
    }

    fn click(&mut self, app: &Application, ui: &Workspace, x: f32, y: f32) -> anyhow::Result<()> {
        let position = self.point_at(app, ui, x, y)?;
        let button = PointerEventButton::Left;
        self.pending_pointer.extend([
            WindowEvent::PointerPressed { position, button },
            WindowEvent::PointerReleased { position, button },
        ]);
        Ok(())
    }

    pub(super) fn point_at(
        &mut self,
        app: &Application,
        ui: &Workspace,
        x: f32,
        y: f32,
    ) -> anyhow::Result<slint::LogicalPosition> {
        // Settle the page tiles at the current scroll position first.
        let _ = ui.window().take_snapshot()?;
        let page = &app.layout.as_ref().expect("open document").pages[0];
        let position = slint::LogicalPosition::new(
            ui.get_viewport_window_x() + ui.get_scroll_x() + page.x + x * page.width,
            ui.get_viewport_window_y() + ui.get_scroll_y() + page.y + y * page.height,
        );
        self.pending_pointer
            .push(WindowEvent::PointerMoved { position });
        Ok(position)
    }

    fn navigation_step(&mut self, app: &mut Application, ui: &Workspace) -> anyhow::Result<()> {
        let Some(tab) = app.tabs.get(app.active) else {
            return Ok(());
        };
        // Each stage waits for the effect of the previous input. The bound turns
        // an ignored key or click into a failure that names its stage.
        self.order_ticks += 1;
        ensure!(
            self.order_ticks < 1500,
            "input had no effect: {}",
            ui.get_status()
        );
        let page = tab.view.page;
        let last = tab.info.pages.len() - 1;
        let scroll = ui.get_scroll_y();
        let bottom = (ui.get_viewport_height() - ui.get_canvas_height()).min(0.0);
        let ready = app.pages.iter().any(|page| page.ready);
        let previous = self.order_scroll_before;
        match self.stage {
            0 if ready && app.link_count(0) == 3 => {
                let tab = &mut app.tabs[app.active];
                tab.view.mode = ViewMode::Continuous;
                tab.view.zoom = Zoom::FitWidth;
                app.go_to(ui, 0);
                self.press(None, Key::End.into());
            }
            1 if scroll < -1.0 && (scroll - bottom).abs() < 1.0 => {
                self.press(None, Key::Home.into());
            }
            2 if page == 0 && scroll > -1.0 => self.press(None, Key::DownArrow.into()),
            3 if scroll < -1.0 => self.press(None, " ".into()),
            4 if scroll < previous - ui.get_viewport_height() / 2.0 => {
                self.press(Some(Key::Shift), " ".into());
            }
            5 if scroll > previous + ui.get_viewport_height() / 2.0 => {
                self.press(None, Key::UpArrow.into());
            }
            6 if page == 0 && scroll > -1.0 && ready => {
                println!("navigation: reading keys scroll by line, screen and document");
                ensure!(!ui.get_link_hover(), "Link pointer shown away from a link");
                self.point_at(app, ui, 0.2, 0.05)?;
            }
            // The jump moves another page under the pointer, so check it first.
            7 if ui.get_link_hover() => self.click(app, ui, 0.2, 0.05)?,
            8 if page == last => {
                self.press(Some(Key::Alt), Key::LeftArrow.into());
            }
            9 if page == 0 && scroll > -1.0 && ready => {
                println!("navigation: page link followed and returned from");
                self.click(app, ui, 0.2, 0.15)?;
            }
            10 if ui.get_status() == "Opening https://example.invalid/reader" => {
                self.click(app, ui, 0.2, 0.25)?;
            }
            11 if ui.get_status().contains("does not open a web page") => {
                println!("navigation: web link opened and file link refused");
                let tab = &mut app.tabs[app.active];
                tab.view.mode = ViewMode::Single;
                tab.view.zoom = Zoom::FitPage;
                app.go_to(ui, 0);
                self.press(None, " ".into());
            }
            12 if page == 1 => self.press(None, Key::RightArrow.into()),
            13 if page == 2 => self.press(None, Key::LeftArrow.into()),
            14 if page == 1 => self.press(Some(Key::Shift), " ".into()),
            15 if page == 0 => {
                println!("navigation: keys turn single pages");
                let _ = slint::quit_event_loop();
            }
            _ => return Ok(()),
        }
        self.order_scroll_before = scroll;
        self.order_ticks = 0;
        self.stage += 1;
        Ok(())
    }
}
