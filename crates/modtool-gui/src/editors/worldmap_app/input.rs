//! Mouse, menu and buttons.

use super::*;

impl WorldMapApp {
    fn close(&mut self, save: bool) {
        let hwnd = self.form.hwnd;
        let Some(editor) = self.editor.as_mut() else {
            self.quit = true;
            return;
        };
        let changed = editor.changed;
        if changed && save {
            self.messages.busy(hwnd, "Saving...", COL_BACKCOLOR);
        } else if changed
            && !self
                .messages
                .ask(hwnd, "Warning", "Unsaved changes. Close anyway?")
        {
            return;
        }
        match editor.close(save) {
            Ok(_) => {
                if changed && save {
                    self.messages.info(hwnd, "Success.", 500, COL_BACKCOLOR);
                }
                self.editor = None;
                self.quit = true;
            }
            Err(error) => self.messages.error(hwnd, &error.to_string()),
        }
    }

    /// Mouse position in the window; F60 has no frame.
    pub(super) fn cursor(&self) -> Option<(i32, i32)> {
        unsafe {
            let mut point: POINT = std::mem::zeroed();
            let mut rect: RECT = std::mem::zeroed();
            (GetCursorPos(&mut point) != 0 && GetWindowRect(self.form.hwnd, &mut rect) != 0)
                .then(|| (point.x - rect.left, point.y - rect.top))
        }
    }

    /// Left click on the map; the picture covers the flags.
    fn click_map(&mut self) {
        let Some((x, y)) = self.cursor() else {
            return;
        };
        if key_down(VK_CONTROL) {
            if self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.selected_connection.is_some())
            {
                self.draw_route();
            }
        } else if let Some(guid) = self.session_at(x, y) {
            self.select_session(&guid);
        }
    }

    /// Right click at a window position (77053): select the session there and
    /// grey the menu entries that do not fit it. `false` outside the map.
    pub fn prepare_menu(&mut self, x: i32, y: i32) -> bool {
        let pixel = MapPixel::new(x - MAP_PICTURE_OFFSET_X, y - MAP_PICTURE_OFFSET_Y);
        if !pixel.is_inside_picture() {
            return false;
        }
        self.add_at = pixel;
        let hit = self.session_at(x, y);
        if let Some(guid) = &hit {
            self.select_session(guid);
        }
        let custom = hit.is_some() && self.selected_session().is_some_and(|row| row.custom);
        if let Some(menu) = self.form.menu_for_var("$MSESSIONCONTEXT") {
            for var in ["$M_BM_DELETE", "$M_BM_RENAME"] {
                if let Some(id) = self.form.menu_items.get(var) {
                    unsafe {
                        EnableMenuItem(menu, *id, if custom { MF_ENABLED } else { MF_GRAYED })
                    };
                }
            }
        }
        true
    }

    fn show_menu(&mut self) {
        let Some((x, y)) = self.cursor() else {
            return;
        };
        if !self.prepare_menu(x, y) {
            return;
        }
        let command = self.form.show_menu_var("$MSESSIONCONTEXT", None);
        if let Some(var) = command.and_then(|id| self.form.menu_var_by_id(id)) {
            self.click(var);
        }
    }

    /// A button, checkbox or menu entry.
    pub fn click(&mut self, var: &str) {
        match var {
            "$WMPIC" => self.click_map(),
            "$WMAUTOBACK" | "$WMSHOWALL" => {
                // The original selects and deletes the routes of other sessions
                // (76716), which counts as a click without a route (77166).
                if var == "$WMAUTOBACK" || !self.form.is_checked("$WMSHOWALL") {
                    self.form.set_enabled_var("$BTCLEAR", false);
                }
                self.refresh_routes();
                self.draw();
            }
            "$BTFLAGSTOGGLE" => self.toggle_other(),
            "$WMREPLACETRELAWNEY" => self.replace_trelawney(),
            "$BTHELPREPLACETRELAWNEY" => {
                crate::windows::help::show("#trelawney", self.lang, &self.resources);
            }
            "$BTSAVE" => self.save_route(false),
            "$BTDELETE" => self.delete_waypoints(),
            "$BTREDUCE" => self.change_waypoints(WorldMapEditor::reduce_route),
            "$BTCLEAR" => self.change_waypoints(WorldMapEditor::clear_route),
            "$M_BM_ADDMODERATE" => self.add_session(SessionRegion::Moderate),
            "$M_BM_ADDCOLONY" => self.add_session(SessionRegion::Colony01),
            "$M_BM_ADDARCTIC" => self.add_session(SessionRegion::Arctic),
            "$BTRENAME" | "$M_BM_RENAME" => self.rename_session(),
            "$BTDELSESSION" | "$M_BM_DELETE" => self.delete_session(key_down(VK_SHIFT)),
            "$BTRESET" => self.reset_sessions(),
            "$BTSAVESET" => self.save_set(),
            "$BTLOADSET" => self.load_set(),
            "$BTCLOSE" => self.close(false),
            "$BTSAVECLOSE" => self.close(true),
            _ => {}
        }
    }

    /// A click into a list.
    pub fn click_list(&mut self, list: &str) {
        match list {
            "$WMFLAGS1" | "$WMFLAGS2" => {
                if let Some(guid) = self.selected_guid(list) {
                    self.select_session(&guid);
                }
            }
            "$CONNECTS" => self.select_route(),
            "$WMLIST" => self.draw(),
            _ => {}
        }
    }

    pub fn dispatch(&mut self, event: UiEvent) {
        let main = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == main => self.close(false),
            UiEvent::Key { vk: VK_ESCAPE, .. } => self.close(false),
            UiEvent::Destroyed { window } if window == main => self.quit = true,
            UiEvent::Command {
                window,
                id,
                code: 0,
            } if window == main => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.click(var);
                }
            }
            UiEvent::Notify { window, id, code } if window == main && code as i32 == NM_CLICK => {
                if let Some(list) = self.form.var_by_control_id(id) {
                    self.click_list(list);
                }
            }
            // The arrow keys choose a session, a route or a point too (45065).
            UiEvent::Notify { window, id, code }
                if window == main && code == crate::ui::tool_dialog::LVN_ITEMCHANGED =>
            {
                match self.form.var_by_control_id(id) {
                    Some(list @ ("$WMFLAGS1" | "$WMFLAGS2")) => {
                        if let Some(guid) = self.selected_guid(list)
                            && self.editor.as_ref().is_some_and(|editor| {
                                editor.selected_session.as_deref() != Some(guid.as_str())
                            })
                        {
                            self.select_session(&guid);
                        }
                    }
                    Some("$CONNECTS") => {
                        let row = self.form.listview_selected("$CONNECTS");
                        let row = row.and_then(|row| self.connections.get(row));
                        let shown = self.editor.as_ref().and_then(|editor| {
                            let route = editor.selected_connection.as_ref()?;
                            Some((route.from_guid.as_str(), route.to_guid.as_str()))
                        });
                        if let Some(row) = row
                            && shown != Some((row.from_guid.as_str(), row.to_guid.as_str()))
                        {
                            self.select_route();
                        }
                    }
                    Some("$WMLIST") => self.draw(),
                    _ => {}
                }
            }
            UiEvent::ContextMenu { window, .. } if window == main => self.show_menu(),
            _ => {}
        }
    }

    /// Run the window. It never opens another editor itself.
    pub fn run_loop(&mut self) -> Option<EditorKind> {
        let end = self
            .opts
            .auto_close_ms
            .map(|ms| self.started + Duration::from_millis(ms));
        while !self.quit && !self.opts.exit_after_bind && end.is_none_or(|end| Instant::now() < end)
        {
            if !pump_messages(15) {
                break;
            }
            for event in drain_events() {
                self.dispatch(event);
                if self.quit {
                    break;
                }
            }
        }
        self.write_report();
        if let Some(mut editor) = self.editor.take() {
            let _ = editor.close(false);
        }
        None
    }
}
