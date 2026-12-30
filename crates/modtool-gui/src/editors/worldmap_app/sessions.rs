//! The session list, the markers on the map and what the menu does with a session.

use super::*;

impl WorldMapApp {
    /// Show the opened map with the default settings of the window.
    pub(super) fn fill(&mut self) {
        let form = &self.form;
        for (list, widths) in [
            ("$WMLIST", [95, 95]),
            ("$WMFLAGS1", [195, 105]),
            ("$WMFLAGS2", [195, 105]),
        ] {
            for (column, width) in widths.into_iter().enumerate() {
                form.listview_set_column_width(list, column, width);
            }
        }
        for (column, width) in [150, 0, 150, 0].into_iter().enumerate() {
            form.listview_set_column_width("$CONNECTS", column, width);
        }
        let shrink = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.replace_trelawney);
        for (check, checked) in [
            ("$WMAUTOBACK", true),
            ("$AUTOSAVE", true),
            ("$WMSHOWALL", false),
            ("$BTFLAGSTOGGLE", false),
            ("$WMREPLACETRELAWNEY", shrink),
        ] {
            form.set_checked(check, checked);
        }
        form.set_visible_var("$WMFLAGS1", true);
        form.set_visible_var("$WMFLAGS2", false);
        form.set_enabled_var("$BTCLEAR", false);
        form.listview_clear("$CONNECTS");
        form.listview_clear("$WMLIST");
        self.connections.clear();
        self.fill_sessions();
    }

    pub(super) fn sessions(&self, known: bool) -> impl Iterator<Item = &SessionRow> {
        self.editor
            .iter()
            .flat_map(|editor| editor.sessions())
            .filter(move |row| row.known == known)
    }

    pub(super) fn selected_session(&self) -> Option<SessionRow> {
        let editor = self.editor.as_ref()?;
        let guid = editor.selected_session.as_deref()?;
        editor
            .sessions()
            .iter()
            .find(|row| row.guid == guid)
            .cloned()
    }

    /// Both session lists and the flags on the map.
    fn fill_sessions(&mut self) {
        for (list, known) in [("$WMFLAGS1", true), ("$WMFLAGS2", false)] {
            self.form.listview_clear(list);
            for (index, row) in self.sessions(known).enumerate() {
                let cells = [&row.display_name, &row.guid, &row.x, &row.y, &row.z];
                self.form.listview_add_row(list, &cells.map(String::clone));
                if row.custom {
                    self.form.listview_set_row_color(list, index, COL_GREEN);
                }
            }
        }
        let form = &self.form;
        let place = |var: &str, position: Option<(i32, i32)>, (w, h): (i32, i32)| {
            if let (Some((x, y)), Some(hwnd)) = (position, form.hwnd_by_var(var)) {
                form.set_rect(hwnd, x, y, w, h);
            }
        };
        let mut known = self.sessions(true);
        let mut others = self.sessions(false);
        for marker in &window_controls().markers {
            let row = known.next();
            let position = row.and_then(marker_position);
            place(
                marker.flag,
                position.map(|(x, y)| (x - 18, y - 40)),
                (36, 40),
            );
            place(marker.label, position.map(|(x, y)| (x - 70, y)), (140, 20));
            if let (Some(row), Some(editor)) = (row, &self.editor) {
                form.set_image(marker.flag, &self.resources, editor.flag_icon(&row.guid));
                form.set_text(marker.label, &row.display_name);
            }
            form.set_visible_var(marker.flag, position.is_some());
            form.set_visible_var(marker.label, position.is_some());
            let position = others.next().and_then(marker_position);
            place(
                marker.other,
                position.map(|(x, y)| (x - 8, y - 8)),
                (16, 16),
            );
        }
        self.show_other_markers();
        self.show_selection();
        self.draw();
    }

    fn show_other_markers(&self) {
        let shown = if self.form.is_checked("$BTFLAGSTOGGLE") {
            self.sessions(false).count()
        } else {
            0
        };
        for (n, marker) in window_controls().markers.iter().enumerate() {
            self.form.set_visible_var(marker.other, n < shown);
        }
    }

    /// Selected list row, yellow name on the map, delete and rename pictures.
    fn show_selection(&self) {
        let selected = self.selected_session();
        let guid = selected.as_ref().map(|row| row.guid.as_str());
        for (list, known) in [("$WMFLAGS1", true), ("$WMFLAGS2", false)] {
            match self
                .sessions(known)
                .position(|row| Some(row.guid.as_str()) == guid)
            {
                Some(index) if self.form.listview_selected(list) == Some(index) => {}
                Some(index) => self.form.listview_select(list, index),
                // An index behind the last row only removes the selection.
                None => self.form.listview_select(list, usize::MAX >> 1),
            }
        }
        for (row, marker) in self.sessions(true).zip(&window_controls().markers) {
            let color = if Some(row.guid.as_str()) == guid {
                COL_YELLOW
            } else {
                WHITE
            };
            self.form.set_fg_color_var(marker.label, Some(color));
        }
        let (delete, rename) = if selected.is_some_and(|row| row.custom) {
            ("bt_delete.bmp", "bt_rename.bmp")
        } else {
            ("bt_delete_d.bmp", "bt_rename_d.bmp")
        };
        self.form
            .set_image("$BTDELSESSION", &self.resources, delete);
        self.form.set_image("$BTRENAME", &self.resources, rename);
    }

    /// Select a session and list its routes (77173).
    pub fn select_session(&mut self, guid: &str) {
        if let Some(editor) = self.editor.as_mut() {
            editor.selected_session = Some(guid.to_owned());
        }
        self.form.set_enabled_var("$BTCLEAR", false);
        self.refresh_routes();
        self.show_selection();
        self.draw();
    }

    /// The session whose flag or marker is at a window position.
    pub(super) fn session_at(&self, x: i32, y: i32) -> Option<String> {
        let hit = |row: &&SessionRow, left: i32, top: i32, w: i32, h: i32| {
            marker_position(row).is_some_and(|(mx, my)| {
                x > mx - left && x < mx - left + w && y > my - top && y < my - top + h
            })
        };
        let other = self
            .form
            .is_checked("$BTFLAGSTOGGLE")
            .then(|| self.sessions(false).find(|row| hit(row, 8, 8, 16, 16)))
            .flatten();
        other
            .or_else(|| self.sessions(true).find(|row| hit(row, 18, 40, 36, 40)))
            .map(|row| row.guid.clone())
    }

    /// "Show other": the sessions without a name instead of the known ones. The
    /// visible list says which session is selected.
    pub(super) fn toggle_other(&mut self) {
        let other = self.form.is_checked("$BTFLAGSTOGGLE");
        self.form.set_visible_var("$WMFLAGS1", !other);
        self.form.set_visible_var("$WMFLAGS2", other);
        let list = if other { "$WMFLAGS2" } else { "$WMFLAGS1" };
        let selected = self.selected_guid(list);
        if let Some(editor) = self.editor.as_mut() {
            editor.selected_session = selected;
        }
        self.show_other_markers();
        self.draw();
    }

    pub(super) fn selected_guid(&self, list: &str) -> Option<String> {
        let row = self.form.listview_selected(list)?;
        Some(self.form.listview_cell(list, row, 1))
    }

    pub(super) fn add_session(&mut self, region: SessionRegion) {
        let names: Vec<String> = self
            .editor
            .iter()
            .flat_map(|editor| editor.sessions())
            .map(|row| row.display_name.clone())
            .collect();
        let (owner, layout) = (self.form.hwnd, &self.layout);
        let selection = ask_new_session(owner, self.lang, &self.resources, layout, region, &names);
        if let Some(selection) = selection {
            self.create_session(self.add_at, &selection);
        }
    }

    pub fn create_session(&mut self, at: MapPixel, selection: &NewSessionSelection) {
        let mut own_range = self.creator_guids();
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        self.messages
            .busy(self.form.hwnd, "Saving...", COL_BACKCOLOR);
        let result = guids::with_registry(&self.resources, |used| {
            // A loaded set of sessions is not in the list yet.
            let _ = used.collect_mod_file(&editor.layout.asset_path());
            for row in editor.sessions() {
                let _ = used.insert_str(&row.guid, "session");
            }
            let registry = match own_range.as_mut() {
                Some(own) => {
                    for guid in used.guids() {
                        own.insert(guid, "used");
                    }
                    own
                }
                None => used,
            };
            editor.add_session(registry, at, selection)
        });
        self.finish_change(result.map(drop));
    }

    /// `--creator`: the GUID range registered for that mod author.
    fn creator_guids(&self) -> Option<GuidRegistry> {
        let creator = guid_allocator_from_options(&self.opts).ok()??;
        let ranges =
            GuidRangeRegistry::load_markdown(self.opts.guid_registry.as_ref()?, ANNO_1800).ok()?;
        let range = *ranges.ranges_for_owner(creator.owner()).first()?;
        Some(GuidRegistry::with_range(range.start, range.end))
    }

    /// Sessions of the game can only be deleted while Shift is held (77379).
    pub fn delete_session(&mut self, shift: bool) {
        let Some(row) = self.selected_session().filter(|row| row.custom || shift) else {
            return;
        };
        if !self.messages.ask(self.form.hwnd, "", "Are you sure?") {
            return;
        }
        self.messages
            .busy(self.form.hwnd, "deleting", COL_BACKCOLOR);
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let result = editor.delete_session(&row.guid, shift);
        self.finish_change(result.map(drop));
    }

    fn finish_change<E: std::fmt::Display>(&mut self, result: Result<(), E>) {
        match result {
            Ok(()) => self
                .messages
                .info(self.form.hwnd, "Success.", 1000, COL_BACKCOLOR),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
        self.refresh_routes();
        self.fill_sessions();
    }

    pub(super) fn rename_session(&mut self) {
        let Some(row) = self.selected_session().filter(|row| row.custom) else {
            return;
        };
        let hwnd = self.form.hwnd;
        let Some(name) = self
            .messages
            .prompt(hwnd, "Session name:", &row.display_name, false)
        else {
            return;
        };
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match editor.rename_session(&row.guid, &name) {
            Ok(_) => self.fill_sessions(),
            Err(error) => self.messages.error(hwnd, &error.to_string()),
        }
    }

    /// Delete all added sessions and open the map again (77308).
    pub(super) fn reset_sessions(&mut self) {
        if !self.messages.ask(self.form.hwnd, "", "Are you sure?") {
            return;
        }
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        match editor.reset_all_custom_sessions() {
            Ok(_) => self.open(),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
    }

    /// "Shrink Crown Falls".
    pub(super) fn replace_trelawney(&mut self) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if let Err(error) =
            editor.set_replace_trelawney(self.form.is_checked("$WMREPLACETRELAWNEY"))
        {
            self.form
                .set_checked("$WMREPLACETRELAWNEY", editor.replace_trelawney);
            self.messages.error(self.form.hwnd, &error.to_string());
        }
    }
}
