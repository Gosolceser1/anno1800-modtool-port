//! The route lists and drawing a route on the map.

use super::*;

impl WorldMapApp {
    /// `REFRESHCONNECTS` (76690): list the routes and empty the waypoints.
    pub(super) fn refresh_routes(&mut self) {
        let form = &self.form;
        form.listview_clear("$CONNECTS");
        form.listview_clear("$WMLIST");
        form.set_enabled_var("$BTCLEAR", false);
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        editor.auto_reverse = form.is_checked("$WMAUTOBACK");
        editor.show_all = form.is_checked("$WMSHOWALL");
        editor.show_other = form.is_checked("$BTFLAGSTOGGLE");
        let selected = editor.selected_session.clone();
        self.connections = editor.select_session(selected.as_deref());
        for row in &self.connections {
            let cells = [&row.from_name, &row.from_guid, &row.to_name, &row.to_guid];
            form.listview_add_row("$CONNECTS", &cells.map(String::clone));
        }
        // 76735
        for (column, width) in [150, 0, 150, 0].into_iter().enumerate() {
            form.listview_set_column_width("$CONNECTS", column, width);
        }
    }

    /// Click on a route: show its waypoints (77132).
    pub(super) fn select_route(&mut self) {
        let row = self
            .form
            .listview_selected("$CONNECTS")
            .and_then(|row| self.connections.get(row));
        self.form.set_enabled_var("$BTCLEAR", row.is_some());
        let (Some(row), Some(editor)) = (row, self.editor.as_mut()) else {
            return;
        };
        if let Err(error) = editor.select_connection(&row.from_guid, &row.to_guid) {
            editor.selected_connection = None;
            editor.clear_route();
            self.messages.error(self.form.hwnd, &error.to_string());
        }
        self.fill_waypoints();
    }

    fn fill_waypoints(&mut self) {
        self.form.listview_clear("$WMLIST");
        for point in self.editor.iter().flat_map(|editor| &editor.route) {
            self.form
                .listview_add_row("$WMLIST", &[point.x.clone(), point.z.clone()]);
        }
        self.draw();
    }

    pub(super) fn change_waypoints(&mut self, change: impl FnOnce(&mut WorldMapEditor)) {
        if let Some(editor) = self.editor.as_mut() {
            change(editor);
            self.fill_waypoints();
        }
    }

    pub(super) fn delete_waypoints(&mut self) {
        let rows = self.form.listview_selected_rows("$WMLIST");
        self.change_waypoints(|editor| editor.delete_route_points(&rows));
        if let Some(last) = self.form.listview_count("$WMLIST").checked_sub(1) {
            self.form.listview_select("$WMLIST", last);
            self.draw();
        }
    }

    /// Draw the selected route while the left button is held (77092): one
    /// waypoint every 100 ms when the mouse moved.
    pub(super) fn draw_route(&mut self) {
        let mut last = (0, 0);
        while key_down(VK_LBUTTON) {
            if let Some(position) = self.cursor() {
                self.draw_route_to(position, &mut last);
            }
            let next = Instant::now() + Duration::from_millis(100);
            while Instant::now() < next && key_down(VK_LBUTTON) {
                if !pump_messages(10) {
                    self.quit = true;
                    return;
                }
            }
        }
        if self.form.is_checked("$AUTOSAVE") {
            self.save_route(true);
        }
    }

    /// Add a waypoint when `position` is more than 5 pixels from `last`.
    pub fn draw_route_to(&mut self, position: (i32, i32), last: &mut (i32, i32)) {
        let pixel = MapPixel::new(
            position.0 - MAP_PICTURE_OFFSET_X,
            position.1 - MAP_PICTURE_OFFSET_Y,
        );
        let moved = (pixel.x - last.0).abs() > 5 || (pixel.z - last.1).abs() > 5;
        let Some(editor) = self
            .editor
            .as_mut()
            .filter(|_| moved && pixel.is_inside_picture())
        else {
            return;
        };
        *last = (pixel.x, pixel.z);
        if let Ok(point) = editor.add_route_point(pixel) {
            self.form.listview_add_row("$WMLIST", &[point.x, point.z]);
            self.draw();
        }
    }

    pub fn save_route(&mut self, quiet: bool) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let Some(route) = editor.selected_connection.clone() else {
            return;
        };
        editor.auto_reverse = self.form.is_checked("$WMAUTOBACK");
        match editor.save_route(&route.from_guid, &route.to_guid) {
            Ok(_) if quiet => {}
            Ok(_) => self
                .messages
                .info(self.form.hwnd, "Success.", 800, COL_GREEN),
            Err(error) => self.messages.error(self.form.hwnd, &error.to_string()),
        }
    }

    /// `WMDRAW` (76740): the map, the route on it, then the flags again.
    pub(super) fn draw(&self) {
        let Some(map) = &self.map else {
            return;
        };
        let route = self.editor.as_ref().map_or(&[][..], |editor| &editor.route);
        let selected = self.form.listview_selected("$WMLIST");
        self.form
            .set_image_rgba("$WMPIC", &compose_worldmap_picture(map, route, selected));
        let paint = |hwnd: Option<HWND>| {
            if let Some(hwnd) = hwnd {
                unsafe {
                    let flags = RDW_INVALIDATE | RDW_UPDATENOW;
                    RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), flags);
                }
            }
        };
        paint(self.form.hwnd_by_var("$WMPIC"));
        for marker in &window_controls().markers {
            for var in [marker.flag, marker.label, marker.other] {
                paint(self.form.hwnd_by_var(var));
            }
        }
        paint(self.form.hwnd_by_instance(HINT_LABEL));
    }
}
