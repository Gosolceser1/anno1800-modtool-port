//! The points of a route: choosing, editing and saving.

use super::*;

/// Reference to the currently loaded route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRef {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Spline name.
    pub spline_name: String,
}

/// Result of [`WorldMapEditor::select_connection`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedRoute {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Spline name.
    pub spline_name: String,
    /// Waypoints loaded from `ApproximationPoints` (world coordinates).
    pub points: Vec<RoutePoint>,
    /// Number of points before the optional `>64` reduction.
    pub original_count: usize,
    /// `true` when [`reduce_route_to_max`] was applied.
    pub reduced: bool,
}

/// Result of [`WorldMapEditor::save_route`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteSaveReport {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Forward spline name.
    pub forward_name: String,
    /// Reverse spline name.
    pub reverse_name: String,
    /// `$WMAUTOBACK`.
    pub auto_reverse: bool,
    /// `true` when a missing reverse spline was created (fix).
    pub reverse_created: bool,
    /// Forward spline was updated.
    pub forward_updated: bool,
    /// Reverse spline was updated.
    pub reverse_updated: bool,
    /// Waypoints written.
    pub points_written: usize,
    /// Control points appended by the spline writer.
    pub control_points_appended: usize,
    /// Approximation points appended by the spline writer.
    pub approximation_points_appended: usize,
    /// Non-fatal notes (for example a missing reverse spline that could not be
    /// created).
    pub warnings: Vec<String>,
}

impl WorldMapEditor {
    /// Select a connection row and load its `ApproximationPoints` into the
    /// route list (the `$CONNECTS` click handler + `AssetFix -l` + the
    /// `$G_REDUCE_SPLINES` reduction, source 77132–77166).
    pub fn select_connection(
        &mut self,
        from_guid: &str,
        to_guid: &str,
    ) -> Result<LoadedRoute, WorldMapError> {
        validate_guid_token(from_guid)?;
        validate_guid_token(to_guid)?;
        if from_guid == to_guid {
            return Err(WorldMapError::Invalid(
                "a route cannot connect a session to itself".to_owned(),
            ));
        }
        let spline_name = format!("{from_guid}_{to_guid}");
        if !self
            .model
            .splines
            .iter()
            .any(|spline| spline.name == spline_name)
        {
            return Err(WorldMapError::SplineNotFound(spline_name));
        }
        let xpath = format!("//SplineData/v[Name='{spline_name}']/ApproximationPoints/i");
        let read = read_splines(&self.xml_path, &xpath)?;
        let original_count = read.points.len();
        let points: Vec<RoutePoint> = read
            .points
            .into_iter()
            .map(|(x, z)| RoutePoint::new(x, z))
            .collect();
        let (points, reduced) = if self.reduce_splines && points.len() > 64 {
            (reduce_route_to_max(&points, 64), true)
        } else {
            (points, false)
        };
        self.selected_connection = Some(ConnectionRef {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name,
        });
        self.route = points.clone();
        Ok(LoadedRoute {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name: self
                .selected_connection
                .as_ref()
                .map(|connection| connection.spline_name.clone())
                .unwrap_or_default(),
            points,
            original_count,
            reduced,
        })
    }

    /// Add a waypoint at a picture position (Ctrl+drag, source 77106–77114).
    pub fn add_route_point(&mut self, pixel: MapPixel) -> Result<RoutePoint, WorldMapError> {
        let point = route_point_from_pixel(pixel)?;
        self.route.push(point.clone());
        self.changed = true;
        Ok(point)
    }

    /// Delete waypoints (`$BTDELETE`, source 77461–77465). Only saving the
    /// route counts as a change of the map, here and in the next two.
    pub fn delete_route_points(&mut self, indices: &[usize]) {
        let mut index = 0;
        self.route.retain(|_| {
            index += 1;
            !indices.contains(&(index - 1))
        });
    }

    /// `$BTCLEAR`: clear the whole route.
    pub fn clear_route(&mut self) {
        self.route.clear();
    }

    /// `$BTREDUCE`: halve the route, see [`halve_route`].
    pub fn reduce_route(&mut self) {
        self.route = halve_route(&self.route);
    }

    /// `$BTSAVE` / `$BTSAVEQUIET` (source 77405–77423): write the current route
    /// to the selected connection's forward spline (and its reverse spline when
    /// `auto_reverse` is set).
    ///
    /// * At least one waypoint is required; all coordinates are validated.
    /// * The forward spline must exist.
    /// * When `auto_reverse` is on and the reverse spline is missing, a reverse
    ///   record is created (fix for the C# `NullReferenceException` crash).
    /// * The spline text uses the legacy `x;-0.181641;z` lines and the
    ///   `FROM;TO;<0|1>` header.
    /// * The XML is saved atomically; the in-memory model is refreshed.
    ///
    /// `ApproximationMapping`/`SegmentLength` are preserved verbatim like the
    /// legacy writer.
    pub fn save_route(
        &mut self,
        from_guid: &str,
        to_guid: &str,
    ) -> Result<RouteSaveReport, WorldMapError> {
        validate_guid_token(from_guid)?;
        validate_guid_token(to_guid)?;
        if from_guid == to_guid {
            return Err(WorldMapError::Invalid(
                "a route cannot connect a session to itself".to_owned(),
            ));
        }
        if self.route.is_empty() {
            return Err(WorldMapError::Invalid(
                "cannot save an empty route (the spline would lose all points)".to_owned(),
            ));
        }
        let forward_name = format!("{from_guid}_{to_guid}");
        let reverse_name = format!("{to_guid}_{from_guid}");
        let mut splines_text = format!(
            "{from_guid};{to_guid};{}\r\n",
            if self.auto_reverse { "1" } else { "0" }
        );
        for (index, point) in self.route.iter().enumerate() {
            let x = spline_coordinate_text(&point.x, &format!("route point {} x", index + 1))?;
            let z = spline_coordinate_text(&point.z, &format!("route point {} z", index + 1))?;
            splines_text.push_str(&format!("{x};{SPLINE_Y};{z}\r\n"));
        }

        let mut document = read_document(&self.xml_path)?;
        if find_spline_node(&document, &forward_name)?.is_none() {
            return Err(WorldMapError::SplineNotFound(forward_name));
        }
        let mut reverse_created = false;
        if self.auto_reverse && find_spline_node(&document, &reverse_name)?.is_none() {
            create_reverse_spline(&mut document, &forward_name, &reverse_name)?;
            reverse_created = true;
        }
        let replace_report: ReplaceSplinesReport =
            replace_splines_in_document(&mut document, &splines_text, &self.xml_path)?;
        save_pretty(&document, &self.xml_path)?;

        let mut warnings: Vec<String> = Vec::new();
        if !replace_report.forward_updated {
            warnings.push(format!("forward spline {forward_name} was not updated"));
        }
        if self.auto_reverse && !replace_report.reverse_updated {
            warnings.push(format!("reverse spline {reverse_name} was not updated"));
        }
        if reverse_created {
            warnings.push(format!(
                "reverse spline {reverse_name} was created by cloning the forward record; its ApproximationMapping was copied from the forward spline"
            ));
        }
        self.reload_model()?;
        self.selected_connection = Some(ConnectionRef {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name: forward_name.clone(),
        });
        self.changed = true;
        let report = RouteSaveReport {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            forward_name,
            reverse_name,
            auto_reverse: self.auto_reverse,
            reverse_created,
            forward_updated: replace_report.forward_updated,
            reverse_updated: replace_report.reverse_updated,
            points_written: self.route.len(),
            control_points_appended: replace_report.control_points_appended,
            approximation_points_appended: replace_report.approximation_points_appended,
            warnings,
        };
        self.last_save = Some(report.clone());
        Ok(report)
    }
}

fn find_spline_node(
    document: &Document,
    spline_name: &str,
) -> Result<Option<NodeId>, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    for record in xpath::select_nodes(document, root, "//SplineData/v")? {
        let matches = document
            .child(record, "Name")
            .map(|name| csharp_inner_text(document, name).trim() == spline_name)
            .unwrap_or(false);
        if matches {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

fn set_direct_child_text(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<(), WorldMapError> {
    if let Some(child) = document.child(parent, name) {
        document.set_text_content(child, value)?;
        return Ok(());
    }
    let child = document.new_element(name)?;
    document.set_text_content(child, value)?;
    document.append_child(parent, child)?;
    Ok(())
}

fn next_spline_id(document: &mut Document) -> Result<u64, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    if let Some(counter) = xpath::select_single(document, root, "//IdCounter")? {
        let current = autoit_int(&csharp_inner_text(document, counter)).max(0) as u64;
        let next = current.saturating_add(1);
        document.set_text_content(counter, &next.to_string())?;
        return Ok(next);
    }
    // Fallback for a map without IdCounter: one past the highest existing
    // spline id.
    let mut maximum = 0u64;
    for record in xpath::select_nodes(document, root, "//SplineData/v")? {
        if let Some(id) = document.child(record, "Id") {
            let value = autoit_int(&csharp_inner_text(document, id));
            if value > 0 {
                maximum = maximum.max(value as u64);
            }
        }
    }
    Ok(maximum.saturating_add(1))
}

/// Create the reverse `<k>`/`<v>` spline record by cloning the forward `<v>`
/// (fix for the legacy `Auto-reverse route` crash on one-directional splines).
///
/// The clone keeps `SegmentLength` and `ApproximationMapping`; `Name` and `Id`
/// are replaced and `IdCounter` is advanced. The spline writer then clears and
/// refills both point containers in reverse order.
fn create_reverse_spline(
    document: &mut Document,
    forward_name: &str,
    reverse_name: &str,
) -> Result<(), WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    let forward = find_spline_node(document, forward_name)?
        .ok_or_else(|| WorldMapError::SplineNotFound(forward_name.to_owned()))?;
    let spline_data = xpath::select_single(document, root, "//SplineData")?
        .ok_or_else(|| WorldMapError::Invalid("SplineData element missing".to_owned()))?;
    let new_id = next_spline_id(document)?;
    let reverse = document.clone_subtree(forward)?;
    set_direct_child_text(document, reverse, "Name", reverse_name)?;
    set_direct_child_text(document, reverse, "Id", &new_id.to_string())?;
    let key = document.new_element("k")?;
    document.set_text_content(key, reverse_name)?;
    document.append_child(spline_data, key)?;
    document.append_child(spline_data, reverse)?;
    Ok(())
}
