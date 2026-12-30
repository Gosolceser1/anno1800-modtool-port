//! Integration tests for the AutoIt world-map / Sessions backend port.
//!
//! English-only. Real-data tests use the bundled ModTool resources under
//! `ModTool_5.5/ModTool` read-only and write only beneath a temporary `mods`
//! directory; they skip gracefully when the data is absent.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::buildmenu::NameTable;
use modtool_features::research::xml_select_value;
use modtool_features::worldmap::{
    BASE_SESSION_REGIONS, ConnectOptions, ConnectionRow, CreateSessionRequest, MapPixel,
    NewSessionDialog, NewSessionSelection, RoutePoint, SESSION_GUID_BASE, SESSION_TRADERS,
    SessionMenuAction, SessionNameCatalog, SessionPeer, SessionRegion, TransferPeer,
    WMDRAW_LINE_PEN_ARGB, WMDRAW_LINE_PEN_SIGNED, WMDRAW_MARKER_DIAMETER, WMDRAW_PEN_WIDTH,
    WMDRAW_SELECT_PEN_ARGB, WMDRAW_SELECT_PEN_SIGNED, WorldMapEditor, WorldMapError,
    WorldMapLayout, build_draw_plan, build_world_map_model, calc_x, calc_z, create_session,
    disable_alien_sessions, draw_worldmap_routes, fc_to_xml_bytes, find_alien_sessions,
    flag_icon_for_region, flag_icon_for_session, get_direction, get_distance, get_duration,
    get_session_region, get_splines_num, halve_route, layout_preview, new_session_fill,
    random_session_name, recalc_x, recalc_z, reduce_route_to_max, refresh_connects,
    route_point_from_pixel, session_menu_items, session_shot_crop, worldmap_route_points,
    xml_to_fc_bytes,
};
use modtool_mods::GuidRegistry;
use modtool_tools::common::read_document;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn app_root() -> PathBuf {
    repo_root().join("ModTool_5.5/ModTool")
}

fn real_app_available() -> bool {
    app_root()
        .join(
            "res/Sessions/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc",
        )
        .is_file()
        && app_root()
            .join("res/Sessions/Moderate/Bermudas.a7t")
            .is_file()
}

fn fc_path() -> PathBuf {
    app_root().join(
        "res/Sessions/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc",
    )
}

/// A layout writing into a temporary Anno `mods` directory while reading the
/// bundled `res` tree read-only.
fn real_layout() -> Option<(tempfile::TempDir, WorldMapLayout)> {
    if !real_app_available() {
        return None;
    }
    let temp = tempfile::tempdir().expect("tempdir");
    let game = temp.path().join("Anno1800");
    fs::create_dir_all(game.join("mods")).expect("mods dir");
    let layout = WorldMapLayout::new(&game, app_root());
    Some((temp, layout))
}

fn base_names() -> NameTable {
    let mut names = NameTable::new();
    names.insert("180023", "Old World");
    names.insert("180025", "New World");
    names.insert("180045", "Arctic");
    names.insert("112132", "Enbesa");
    names.insert("110934", "Cape Trelawney");
    names
}

fn all_names(editor: &WorldMapEditor) -> NameTable {
    let mut names = editor.names().clone();
    for row in editor.sessions() {
        if !row.known {
            names.insert(row.guid.clone(), format!("Session {}", row.guid));
        }
    }
    names
}

fn select(doc: &Document, xpath: &str) -> String {
    xml_select_value(doc, xpath)
        .expect("xpath")
        .unwrap_or_default()
}

fn read_xml(path: &Path) -> Document {
    read_document(path).expect("read XML")
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("read text file")
}

fn session_names(editor: &WorldMapEditor) -> Vec<String> {
    editor
        .sessions()
        .iter()
        .map(|row| row.guid.clone())
        .collect()
}

fn asset_modop_count(asset: &Document, xpath: &str) -> usize {
    let root = asset.root_element().expect("root");
    modtool_tools::xpath::select_nodes(asset, root, xpath)
        .map(|nodes| nodes.len())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// FC <-> XML (FileDBReader fctohex / hextofc)
// ---------------------------------------------------------------------------

#[test]
fn real_fc_to_xml_round_trip_preserves_structure_and_binary_blocks() {
    let fc_path = fc_path();
    if !fc_path.is_file() {
        eprintln!("skipping real FC test: {} not present", fc_path.display());
        return;
    }
    let original_fc = fs::read(&fc_path).expect("read fc");
    let xml = fc_to_xml_bytes(&original_fc).expect("fctohex");
    let xml_text = String::from_utf8(xml.clone()).expect("XML is UTF-8");
    assert!(xml_text.starts_with("<Content>"));
    assert!(xml_text.ends_with("</Content>"));
    assert!(
        !xml_text.contains("CDATA[  "),
        "raw binary CDATA blocks must be converted to hex text"
    );

    let doc = Document::parse_bytes(&xml).expect("parse converted XML");
    assert_eq!(asset_modop_count(&doc, "//DummyRoot/Groups/i"), 21);
    assert_eq!(asset_modop_count(&doc, "//Dummies/i"), 21);
    assert_eq!(select(&doc, "//IdCounter"), "216");
    assert_eq!(asset_modop_count(&doc, "//SplineData/k"), 85);
    assert_eq!(asset_modop_count(&doc, "//SplineData/v"), 85);
    // The first ApproximationMapping block starts with int32 32 then 0, 36, ...
    assert_eq!(
        select(
            &doc,
            "//SplineData/v[Name='110934_103943']/ApproximationMapping"
        ),
        "CDATA[00000000240000003C0000006C00000084000000900000009C000000A8000000]"
    );
    assert_eq!(
        select(&doc, "//SplineData/v[Name='110934_103943']/Name"),
        "110934_103943"
    );

    // hextofc: back to FC, then fctohex again -> identical XML content.
    let fc_again = xml_to_fc_bytes(&xml).expect("hextofc");
    assert!(!fc_again.starts_with(b"<Content>"));
    assert!(fc_again.len() > 600_000);
    let xml_again = fc_to_xml_bytes(&fc_again).expect("fctohex 2");
    let doc_again = Document::parse_bytes(&xml_again).expect("parse 2");
    for xpath in [
        "//SplineData/k",
        "//Dummies/i/Name",
        "//DummyRoot/Groups/i/Name",
        "//IdCounter",
        "//SplineData/v/Name",
        "//SplineData/v[Name='110934_103943']/ApproximationMapping",
        "//SplineData/v[Name='110934_103943']/ControlPoints/i/x",
        "//SplineData/v[Name='110934_103943']/ApproximationPoints/i/z",
    ] {
        assert_eq!(
            modtool_features::research::xml_select_values(&doc, xpath).expect("first"),
            modtool_features::research::xml_select_values(&doc_again, xpath).expect("second"),
            "round-trip changed {xpath}"
        );
    }

    // Malformed FC data is reported, not panicked on.
    assert!(matches!(
        fc_to_xml_bytes(b"<DummyRoot>CDATA[\x01"),
        Err(WorldMapError::MalformedFc(_))
    ));
    assert!(matches!(
        fc_to_xml_bytes(b"CDATA[\xFF\xFF\xFF\x7Fabc]"),
        Err(WorldMapError::MalformedFc(_))
    ));
    assert!(matches!(
        xml_to_fc_bytes(b"<Content><A>CDATA[XYZ]</A></Content>"),
        Err(WorldMapError::MalformedFc(_))
    ));
    // Short closing tags are expanded (FileDBReader CorrectEmptyClosingTag).
    let expanded = fc_to_xml_bytes(b"<R><A></></R>").expect("short close");
    let expanded_text = String::from_utf8(expanded).expect("utf8");
    assert!(expanded_text.contains("<A></A>"));
}

// ---------------------------------------------------------------------------
// Pure geometry
// ---------------------------------------------------------------------------

#[test]
fn geometry_matches_autoi_and_retail_direction_conventions() {
    assert!((calc_x(580.0) - 0.0).abs() < 1e-12);
    assert!((calc_z(468.0) - 0.0).abs() < 1e-12);
    assert!((calc_x(0.0) - 34.117_647_058_823_53).abs() < 1e-9);
    assert!((recalc_x(0.0) - 580.0).abs() < 1e-12);
    assert!((recalc_z(0.0) - 468.0).abs() < 1e-12);
    for pixel in [0.0_f64, 1.0, 50.0, 123.456, 500.0, 1024.0] {
        assert!((recalc_x(calc_x(pixel)) - pixel).abs() < 1e-9);
        assert!((recalc_z(calc_z(pixel)) - pixel).abs() < 1e-9);
    }
    assert!((recalc_x(-7.068140) - 700.158_38).abs() < 1e-9);
    assert!((recalc_z(3.241574) - 523.106_758).abs() < 1e-9);
    // GETDISTANCE = Int(100 * sqrt(dx^2 + dy^2)); GETDURATION = 100 * that.
    assert_eq!(get_distance(0.0, 3.0, 0.0, 4.0), 500);
    assert_eq!(get_duration(0.0, 3.0, 0.0, 4.0), 50_000);
    assert_eq!(get_distance(0.0, 0.0, 0.0, 0.0), 0);
    // The legacy straight-line approximation does not reproduce the
    // hand-authored retail durations (202800 vs 270000 for Old World -> New
    // World); this pins the preserved formula.
    let old = (-0.795_442_f64, -0.343_082_f64);
    let new = (16.128_237_f64, 10.544_896_f64);
    assert_eq!(get_distance(old.0, new.0, old.1, new.1), 2012);
    assert_eq!(get_duration(old.0, new.0, old.1, new.1), 201_200);

    // Retail TransferData confirms the unusual direction convention:
    // from Old World to New World => SouthWest; to Arctic => NorthWest.
    assert_eq!(
        get_direction(old.0, new.0, old.1, new.1),
        "SouthWest",
        "retail 180023 -> 180025 is SouthWest"
    );
    let arctic = (14.212_831_f64, -17.091_898_f64);
    assert_eq!(
        get_direction(old.0, arctic.0, old.1, arctic.1),
        "NorthWest",
        "retail 180023 -> 180045 is NorthWest"
    );
    assert_eq!(get_direction(0.0, -1.0, 0.0, 1.0), "SouthEast");
    assert_eq!(get_direction(0.0, 1.0, 0.0, -1.0), "NorthWest");
    // Equal coordinates fall into North/East, exactly like the two `Else`
    // branches of GETDIRECTION.
    assert_eq!(get_direction(0.0, 0.0, 0.0, 0.0), "NorthEast");

    // Route points from picture pixels use StringFormat("%.6f", CALCX/CALCZ).
    let point = route_point_from_pixel(MapPixel::new(500, 400)).expect("point");
    assert_eq!(point.x, "4.705882");
    assert_eq!(point.z, "-4.000000");
    let origin = route_point_from_pixel(MapPixel::new(580, 468)).expect("origin");
    assert_eq!(origin.x, "0.000000");
    assert_eq!(origin.z, "0.000000");
    assert!(matches!(
        route_point_from_pixel(MapPixel::new(1024, 400)),
        Err(WorldMapError::OutsideMap { .. })
    ));
    assert!(matches!(
        route_point_from_pixel(MapPixel::new(0, 400)),
        Err(WorldMapError::OutsideMap { .. })
    ));
}

#[test]
fn route_draw_plan_and_waypoint_reduction() {
    let route = vec![
        modtool_features::worldmap::RoutePoint::new("0", "0"),
        modtool_features::worldmap::RoutePoint::new("11.9", "11.9"),
        modtool_features::worldmap::RoutePoint::new("-11.9", "-11.9"),
    ];
    let plan = build_draw_plan(&route, Some(1)).expect("draw plan");
    assert_eq!(plan.points.len(), 3);
    assert_eq!(plan.segments.len(), 2);
    // RECALCX(0)+10 = 590; RECALCZ(0)+50 = 518.
    assert!((plan.points[0].x - 590.0).abs() < 1e-9);
    assert!((plan.points[0].y - 518.0).abs() < 1e-9);
    assert!((plan.points[1].x - 387.7).abs() < 1e-9);
    assert!((plan.points[1].y - 720.3).abs() < 1e-9);
    let marker = plan.marker.expect("selected marker");
    assert!((marker.x - (plan.points[1].x - 2.0)).abs() < 1e-9);
    assert!((marker.y - (plan.points[1].y - 2.0)).abs() < 1e-9);
    assert_eq!((marker.width, marker.height), (4.0, 4.0));
    // Out-of-range selection is ignored; invalid coordinates are errors.
    assert!(
        build_draw_plan(&route, Some(9))
            .expect("plan")
            .marker
            .is_none()
    );
    assert!(matches!(
        build_draw_plan(
            &[modtool_features::worldmap::RoutePoint::new("abc", "0")],
            None
        ),
        Err(WorldMapError::InvalidCoordinate { .. })
    ));
    let empty = build_draw_plan(&[], None).expect("empty plan");
    assert!(empty.segments.is_empty());
    assert!(empty.marker.is_none());

    // Reduction: endpoints are always preserved and the count shrinks.
    use modtool_features::worldmap::RoutePoint;
    let points: Vec<RoutePoint> = (0..169)
        .map(|index| RoutePoint::new(format!("{}.000000", index), "0.000000"))
        .collect();
    let halved = halve_route(&points[..5]);
    assert_eq!(halved.len(), 3);
    assert_eq!(halved.first().unwrap().x, "0.000000");
    assert_eq!(halved.last().unwrap().x, "4.000000");
    assert_eq!(halved[1].x, "2.000000");
    assert_eq!(halve_route(&points[..2]), points[..2].to_vec());
    let reduced = reduce_route_to_max(&points, 64);
    assert!(reduced.len() <= 64, "got {}", reduced.len());
    assert_eq!(reduced.first().unwrap().x, "0.000000");
    assert_eq!(reduced.last().unwrap().x, "168.000000");
    assert!(reduced.len() < points.len());
}

// ---------------------------------------------------------------------------
// WMDRAW pixel renderer
// ---------------------------------------------------------------------------

fn rgba_image(width: u32, height: u32, fill: [u8; 4]) -> Vec<u8> {
    let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&fill);
    }
    pixels
}

fn pixel_at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    [
        pixels[offset],
        pixels[offset + 1],
        pixels[offset + 2],
        pixels[offset + 3],
    ]
}

fn changed_count(pixels: &[u8], base: [u8; 4]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel != base)
        .count()
}

#[test]
fn wmdraw_pen_colors_and_route_points_match_source() {
    assert_eq!(WMDRAW_LINE_PEN_SIGNED, -2_130_706_433);
    assert_eq!(WMDRAW_LINE_PEN_SIGNED as u32, 0x80FF_FFFF);
    assert_eq!(WMDRAW_LINE_PEN_ARGB, 0x80FF_FFFF);
    assert_eq!(
        WMDRAW_LINE_PEN_ARGB.to_be_bytes(),
        [0x80, 0xFF, 0xFF, 0xFF],
        "50% white"
    );
    assert_eq!(WMDRAW_SELECT_PEN_SIGNED, -8_323_200);
    assert_eq!(WMDRAW_SELECT_PEN_SIGNED as u32, 0xFF80_FF80);
    assert_eq!(WMDRAW_SELECT_PEN_ARGB, 0xFF80_FF80);
    assert_eq!(
        WMDRAW_SELECT_PEN_ARGB.to_be_bytes(),
        [0xFF, 0x80, 0xFF, 0x80],
        "opaque light green"
    );
    assert_eq!(WMDRAW_PEN_WIDTH, 2);
    assert_eq!(WMDRAW_MARKER_DIAMETER, 4.0);

    let route = vec![
        RoutePoint::new("0", "0"),
        RoutePoint::new("11.9", "11.9"),
        RoutePoint::new("-11.9", "-11.9"),
    ];
    assert_eq!(
        worldmap_route_points(&route).unwrap(),
        vec![(590, 518), (388, 720), (792, 316)],
        "RECALCX/RECALCZ + (10, 50), rounded to nearest pixel"
    );
    assert!(matches!(
        worldmap_route_points(&[RoutePoint::new("bad", "0")]),
        Err(WorldMapError::InvalidCoordinate { .. })
    ));
    // Extreme coordinates saturate to i32 instead of wrapping/panicking.
    assert_eq!(
        worldmap_route_points(&[RoutePoint::new("1e300", "-1e300")]).unwrap(),
        vec![(i32::MIN, i32::MIN)]
    );
    assert_eq!(
        worldmap_route_points(&[RoutePoint::new("-1e300", "1e300")]).unwrap(),
        vec![(i32::MAX, i32::MAX)]
    );
}

#[test]
fn wmdraw_draws_width_two_lines_with_source_over_blending() {
    let base = [0, 0, 128, 255]; // dark blue
    let full_blend = [128, 128, 192, 255]; // 0x80FFFFFF over dark blue

    // Horizontal line: two full rows (9, 10), flat ends at x=10..20.
    let mut pixels = rgba_image(64, 40, base);
    draw_worldmap_routes(&mut pixels, 64, 40, &[(10, 10), (20, 10)], None);
    for x in 10..20 {
        for y in [9, 10] {
            assert_eq!(
                pixel_at(&pixels, 64, x, y),
                full_blend,
                "horizontal ({x},{y})"
            );
        }
    }
    for (x, y) in [
        (9, 9),
        (9, 10),
        (20, 9),
        (20, 10),
        (10, 8),
        (10, 11),
        (15, 8),
        (15, 11),
        (0, 0),
        (63, 39),
    ] {
        assert_eq!(pixel_at(&pixels, 64, x, y), base, "untouched ({x},{y})");
    }
    assert_eq!(changed_count(&pixels, base), 20, "exact 2px x 10px segment");

    // Vertical line: two full columns (29, 30), flat ends at y=5..20.
    let mut pixels = rgba_image(64, 40, base);
    draw_worldmap_routes(&mut pixels, 64, 40, &[(30, 5), (30, 20)], None);
    for x in [29, 30] {
        for y in 5..20 {
            assert_eq!(
                pixel_at(&pixels, 64, x, y),
                full_blend,
                "vertical ({x},{y})"
            );
        }
    }
    for (x, y) in [
        (28, 5),
        (31, 5),
        (29, 4),
        (30, 4),
        (29, 20),
        (30, 20),
        (0, 0),
    ] {
        assert_eq!(pixel_at(&pixels, 64, x, y), base, "untouched ({x},{y})");
    }
    assert_eq!(changed_count(&pixels, base), 30, "exact 2px x 15px segment");

    // Diagonal line: full coverage on the centerline, fractional AA sides.
    let mut pixels = rgba_image(32, 32, base);
    draw_worldmap_routes(&mut pixels, 32, 32, &[(5, 5), (15, 15)], None);
    for i in 5..15 {
        assert_eq!(
            pixel_at(&pixels, 32, i, i),
            full_blend,
            "diagonal ({i},{i})"
        );
    }
    let side_a = pixel_at(&pixels, 32, 11, 10);
    let side_b = pixel_at(&pixels, 32, 10, 11);
    assert_eq!(side_a, side_b, "symmetric anti-aliased sides");
    assert_ne!(side_a, base);
    assert_ne!(side_a, full_blend);
    assert!(
        side_a[0] > 0 && side_a[0] < full_blend[0] && side_a[2] > 128 && side_a[2] < full_blend[2],
        "{side_a:?}"
    );
    assert_eq!(pixel_at(&pixels, 32, 4, 4), base);
    assert_eq!(pixel_at(&pixels, 32, 15, 15), base);
    assert_eq!(pixel_at(&pixels, 32, 13, 10), base);
    let diagonal_changed = changed_count(&pixels, base);
    assert!(
        diagonal_changed > 10,
        "expected core + AA sides, got {diagonal_changed}"
    );

    // Transparent destination: straight-alpha SourceOver yields white at 128 alpha.
    let transparent = [0, 0, 0, 0];
    let mut pixels = rgba_image(16, 16, transparent);
    draw_worldmap_routes(&mut pixels, 16, 16, &[(2, 4), (12, 4)], None);
    assert_eq!(pixel_at(&pixels, 16, 5, 3), [255, 255, 255, 128]);
    assert_eq!(pixel_at(&pixels, 16, 5, 4), [255, 255, 255, 128]);
    assert_eq!(pixel_at(&pixels, 16, 5, 2), transparent);

    // Zero-length segments draw nothing.
    let mut pixels = rgba_image(8, 8, base);
    draw_worldmap_routes(&mut pixels, 8, 8, &[(3, 3), (3, 3)], None);
    assert_eq!(changed_count(&pixels, base), 0);
}

#[test]
fn wmdraw_draws_selected_marker_and_clips_at_image_borders() {
    let base = [0, 0, 128, 255];
    let select = [128, 255, 128, 255]; // opaque 0xFF80FF80
    let line_blend = [128, 128, 192, 255];

    // Single point + selection: 4x4 ellipse at (16-2, 16-2) = (14, 14).
    let mut pixels = rgba_image(40, 40, base);
    draw_worldmap_routes(&mut pixels, 40, 40, &[(16, 16)], Some(0));
    for (x, y) in [
        (14, 14),
        (15, 14),
        (16, 14),
        (17, 14),
        (14, 15),
        (17, 15),
        (14, 16),
        (17, 16),
        (14, 17),
        (15, 17),
        (16, 17),
        (17, 17),
    ] {
        assert_eq!(
            pixel_at(&pixels, 40, x, y),
            select,
            "marker border ({x},{y})"
        );
    }
    let inner = pixel_at(&pixels, 40, 15, 15);
    for (x, y) in [(15, 15), (16, 15), (15, 16), (16, 16)] {
        assert_eq!(pixel_at(&pixels, 40, x, y), inner, "inner AA ({x},{y})");
    }
    assert_ne!(inner, base);
    assert_ne!(inner, select);
    // Width-2 pen is centered on the radius-2 outline: ~1 px halo outside
    // the nominal 4x4 box; pixels beyond radius 3.5 stay untouched.
    let halo = pixel_at(&pixels, 40, 13, 15);
    assert_ne!(halo, base);
    assert_ne!(halo, select);
    for (x, y) in [(12, 16), (13, 13), (18, 18), (19, 16), (16, 12), (16, 19)] {
        assert_eq!(pixel_at(&pixels, 40, x, y), base, "outside ({x},{y})");
    }

    // Out-of-range selection, empty route and unselected single point draw nothing.
    let mut pixels = rgba_image(40, 40, base);
    draw_worldmap_routes(&mut pixels, 40, 40, &[(16, 16)], Some(5));
    assert_eq!(changed_count(&pixels, base), 0);
    let mut pixels = rgba_image(40, 40, base);
    draw_worldmap_routes(&mut pixels, 40, 40, &[], Some(0));
    assert_eq!(changed_count(&pixels, base), 0);
    let mut pixels = rgba_image(40, 40, base);
    draw_worldmap_routes(&mut pixels, 40, 40, &[(16, 16)], None);
    assert_eq!(changed_count(&pixels, base), 0);

    // Route line + selected marker at the first point.
    let mut pixels = rgba_image(40, 40, base);
    draw_worldmap_routes(&mut pixels, 40, 40, &[(5, 10), (20, 10)], Some(0));
    assert_eq!(pixel_at(&pixels, 40, 3, 9), select);
    assert_eq!(pixel_at(&pixels, 40, 10, 9), line_blend);
    assert_eq!(pixel_at(&pixels, 40, 10, 10), line_blend);

    // Clipping at borders: segments crossing/outside stay inside bounds.
    let mut pixels = rgba_image(32, 24, base);
    draw_worldmap_routes(&mut pixels, 32, 24, &[(-20, 10), (5, 10), (5, 30)], Some(2));
    for (x, y) in [(0, 9), (0, 10), (4, 9), (5, 10)] {
        assert_eq!(
            pixel_at(&pixels, 32, x, y),
            line_blend,
            "clipped horizontal ({x},{y})"
        );
    }
    // The two width-2 draws overlap at the polyline corner (4,10), so the
    // semi-transparent pen is SourceOver-blended twice there.
    assert_eq!(pixel_at(&pixels, 32, 4, 10), [192, 192, 224, 255]);
    for x in [4, 5] {
        assert_eq!(
            pixel_at(&pixels, 32, x, 23),
            line_blend,
            "clipped vertical ({x},23)"
        );
    }
    for (x, y) in [(5, 9), (0, 11), (5, 0), (0, 0)] {
        assert_eq!(
            pixel_at(&pixels, 32, x, y),
            base,
            "clip untouched ({x},{y})"
        );
    }

    // A selected marker right on the image edge is clipped without panicking.
    let mut edge = rgba_image(8, 8, base);
    draw_worldmap_routes(&mut edge, 8, 8, &[(1, 1)], Some(0));
    assert_eq!(pixel_at(&edge, 8, 2, 0), select);
    assert_eq!(pixel_at(&edge, 8, 0, 2), select);

    // Fully out-of-bounds segments, extreme coordinates, empty/degenerate
    // canvases and short buffers never panic.
    let mut outside = rgba_image(8, 8, base);
    draw_worldmap_routes(
        &mut outside,
        8,
        8,
        &[
            (-100, -100),
            (-60, -80),
            (i32::MIN, i32::MIN),
            (i32::MAX, i32::MAX),
        ],
        Some(3),
    );
    draw_worldmap_routes(&mut [], 0, 0, &[(0, 0)], Some(0));
    draw_worldmap_routes(&mut [], 4, 4, &[(0, 0), (4, 4)], Some(0));
    let mut short = rgba_image(1, 1, base);
    draw_worldmap_routes(&mut short, 4, 4, &[(0, 0), (4, 4)], Some(0));
    assert_eq!(short.len(), 4);
}

// ---------------------------------------------------------------------------
// Model / REFRESHCONNECTS / GETSPLINESNUM
// ---------------------------------------------------------------------------

const MODEL_XML: &str = r#"<Content>
  <DummyRoot>
    <Groups>
      <i><Name>180023</Name><Dummies><i><Name>180023_0</Name><Position><x>-0.795442</x><y>-0.249013</y><z>-0.343082</z></Position></i></Dummies><Id>95</Id></i>
      <i><Name>180025</Name><Dummies><i><Name>180025_0</Name><Position><x>16.128237</x><y>-0.123510</y><z>10.544896</z></Position></i></Dummies><Id>93</Id></i>
      <i><Name>800384</Name><Dummies><i><Name>800384_0</Name><Position><x>17.191269</x><y>-0.101748</y><z>-15.118542</z></Position></i></Dummies><Id>94</Id></i>
      <i><Name>1999807000</Name><Dummies><i><Name>1999807000_0</Name><Position><x>1.000000</x><y>-0.181641</y><z>2.000000</z></Position></i></Dummies><Id>99</Id></i>
    </Groups>
    <Dummies></Dummies>
    <Id>2</Id>
  </DummyRoot>
  <IdCounter>216</IdCounter>
  <SplineData>
    <k>180023_180025</k>
    <v><Name>180023_180025</Name><ControlPoints><i><x>0</x><y>-0.181641</y><z>0</z></i></ControlPoints><ApproximationPoints><i><x>0.000000</x><y>-0.181641</y><z>0.000000</z></i><i><x>1.000000</x><y>-0.181641</y><z>1.000000</z></i></ApproximationPoints><ApproximationMapping>CDATA[010203]</ApproximationMapping><Id>1</Id></v>
    <k>180023_800384</k>
    <v><Name>180023_800384</Name><ControlPoints><i><x>0</x><y>-0.181641</y><z>0</z></i></ControlPoints><ApproximationPoints><i><x>0.000000</x><y>-0.181641</y><z>0.000000</z></i></ApproximationPoints><Id>2</Id></v>
    <k>180025_180023</k>
    <v><Name>180025_180023</Name><ControlPoints></ControlPoints><ApproximationPoints></ApproximationPoints><Id>3</Id></v>
    <k>800384_1999807000</k>
  </SplineData>
</Content>
"#;

#[test]
fn model_named_other_and_missing_approximation_rules_match_refreshconnects() {
    let document = Document::parse(MODEL_XML).expect("parse model");
    let mut names = NameTable::new();
    names.insert("180023", "Old World");
    names.insert("180025", "New World");
    names.insert("1999807000", "My Colony");
    // 800384 has no name -> "other".
    let model = build_world_map_model(&document, &names).expect("model");
    assert_eq!(model.sessions.len(), 4);
    let old = model
        .sessions
        .iter()
        .find(|row| row.guid == "180023")
        .unwrap();
    assert_eq!(old.raw_name, "180023_0");
    assert_eq!(old.display_name, "Old World");
    assert!(old.known && !old.custom);
    let other = model
        .sessions
        .iter()
        .find(|row| row.guid == "800384")
        .unwrap();
    assert_eq!(other.display_name, "800384");
    assert!(!other.known && !other.custom);
    let custom = model
        .sessions
        .iter()
        .find(|row| row.guid == "1999807000")
        .unwrap();
    assert!(custom.known && custom.custom);
    assert_eq!(model.splines.len(), 4);
    assert_eq!(
        get_splines_num(&model),
        2,
        "the two 180023<->180025 routes resolve both names; 800384-pairs are 'other'"
    );

    // Missing approximation detection: 180023_800384 has only one point,
    // 180025_180023 has none, 800384_1999807000 has no <v> at all.
    let options = ConnectOptions {
        detect_empty: true,
        show_other: true,
        show_all: true,
        auto_reverse: false,
        selected_session: None,
    };
    let rows = refresh_connects(&model, &options);
    assert_eq!(rows.len(), 4);
    let missing: Vec<_> = rows
        .iter()
        .filter(|row| row.missing_approximation)
        .map(|row| row.spline_name.as_str())
        .collect();
    assert_eq!(
        missing,
        vec!["180023_800384", "180025_180023", "800384_1999807000"]
    );
    let ok = rows
        .iter()
        .find(|row| row.spline_name == "180023_180025")
        .unwrap();
    assert_eq!(ok.approximation_points, 2);
    assert!(!ok.missing_approximation);
    assert_eq!(ok.from_name, "Old World");
    assert_eq!(ok.to_name, "New World");

    // Without `show_other`, a row needs both names.
    let rows = refresh_connects(
        &model,
        &ConnectOptions {
            detect_empty: false,
            show_other: false,
            show_all: true,
            ..ConnectOptions::default()
        },
    );
    let names_list: Vec<_> = rows.iter().map(|row| row.spline_name.as_str()).collect();
    assert_eq!(
        names_list,
        vec!["180023_180025", "180025_180023"],
        "800384 pairs are hidden as 'other' unless Show other is checked"
    );

    // Session filter: auto-reverse keeps routes starting at the selection;
    // otherwise routes touching it in either direction remain. No selection
    // filters everything out unless show_all is set.
    let filter = |options: ConnectOptions| {
        refresh_connects(&model, &options)
            .into_iter()
            .map(|row| row.spline_name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        filter(ConnectOptions {
            show_other: true,
            selected_session: Some("180023".to_owned()),
            auto_reverse: true,
            ..ConnectOptions::default()
        }),
        vec!["180023_180025".to_owned(), "180023_800384".to_owned()]
    );
    assert_eq!(
        filter(ConnectOptions {
            show_other: true,
            selected_session: Some("180023".to_owned()),
            auto_reverse: false,
            ..ConnectOptions::default()
        }),
        vec![
            "180023_180025".to_owned(),
            "180023_800384".to_owned(),
            "180025_180023".to_owned()
        ]
    );
    assert!(filter(ConnectOptions::default()).is_empty());
    assert_eq!(
        filter(ConnectOptions {
            show_other: true,
            show_all: true,
            ..ConnectOptions::default()
        })
        .len(),
        4
    );
}

// ---------------------------------------------------------------------------
// Session names, layouts, menu, flags, crop, alien sessions
// ---------------------------------------------------------------------------

#[test]
fn session_names_layouts_and_dialog_follow_getsessionname() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping session-name test: bundled res/Sessions not present");
        return;
    };
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Moderate).expect("moderate"),
        vec![
            "Bermudas".to_owned(),
            "Caligula".to_owned(),
            "Lucious Glory".to_owned(),
            "Pogo's Paradise".to_owned(),
            "Trelawny Reloaded".to_owned()
        ]
    );
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Arctic).expect("arctic"),
        vec![
            "Cap Nord".to_owned(),
            "Coldtown".to_owned(),
            "Drönland".to_owned(),
            "Packeis".to_owned()
        ]
    );
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Colony01).expect("colony"),
        vec![
            "Cuba Libre".to_owned(),
            "Esperanzo".to_owned(),
            "Guacamola".to_owned(),
            "Jara".to_owned(),
            "Naxico".to_owned()
        ]
    );
    assert_eq!(
        new_session_fill(&layout, SessionRegion::Africa).expect("africa"),
        vec![
            "Aghuna".to_owned(),
            "Am-Kadena".to_owned(),
            "Moroh".to_owned(),
            "Simbaka".to_owned(),
            "Sorajo".to_owned()
        ]
    );
    // A missing region directory yields an empty list.
    let empty_app = tempfile::tempdir().expect("tempdir");
    let empty_layout = WorldMapLayout::new(empty_app.path().join("game"), empty_app.path());
    assert!(
        new_session_fill(&empty_layout, SessionRegion::Moderate)
            .expect("empty")
            .is_empty()
    );

    let default_preview =
        layout_preview(&layout, SessionRegion::Moderate, None).expect("default preview");
    assert!(default_preview.a7t.ends_with("Moderate/Moderate.a7t"));
    assert!(default_preview.a7te.ends_with("Moderate/Moderate.a7te"));
    assert!(
        default_preview
            .a7tinfo
            .ends_with("Moderate/Moderate.a7tinfo")
    );
    assert!(default_preview.png.ends_with("Moderate/Moderate.png"));
    assert!(default_preview.a7t.is_file());
    let bermudas =
        layout_preview(&layout, SessionRegion::Moderate, Some("Bermudas")).expect("bermudas");
    assert!(bermudas.a7t.ends_with("Moderate/Bermudas.a7t"));
    assert!(bermudas.a7tinfo.is_file());
    assert!(matches!(
        layout_preview(&layout, SessionRegion::Moderate, Some("../Moderate")),
        Err(WorldMapError::Invalid(_))
    ));

    let catalog = SessionNameCatalog::load(&layout);
    assert_eq!(
        catalog.names.first().map(String::as_str),
        Some("Pogobuckel's Paradise")
    );
    assert!(
        catalog.names.len() > 200,
        "names.txt supplies the random-name pool"
    );
    assert!(catalog.names.contains(&"Mumbo Jimbo".to_owned()));
    // random_session_name avoids existing names and is deterministic.
    let chosen = random_session_name(&["A".to_owned(), "B".to_owned()], &["A".to_owned()], 77);
    assert_eq!(chosen, "B");
    assert_eq!(
        random_session_name(&["A".to_owned()], &["A".to_owned()], 1),
        ""
    );
    let first = random_session_name(&catalog.names, &[], 42);
    let second = random_session_name(&catalog.names, &[], 42);
    assert_eq!(first, second);
    assert!(!first.is_empty());
    // Excluding every name but one forces that name (tiny pool for determinism).
    assert_eq!(
        random_session_name(
            &["Alpha".to_owned(), "Beta".to_owned(), "Gamma".to_owned()],
            &["Alpha".to_owned(), "Gamma".to_owned()],
            9
        ),
        "Beta"
    );

    let existing_names = vec!["Old World".to_owned()];
    let mut dialog = NewSessionDialog::new(
        &layout,
        &catalog,
        "New session name:",
        "",
        SessionRegion::Moderate,
        &existing_names,
        1234,
    )
    .expect("dialog");
    assert!(!dialog.name.is_empty());
    assert_eq!(dialog.keyboard_shortcut, "Keypad 7");
    assert_eq!(dialog.traders, [false; 6]);
    assert_eq!(dialog.layouts.len(), 5);
    let preview = dialog
        .choose_layout(&layout, "Bermudas")
        .expect("choose layout");
    assert_eq!(dialog.name, "Bermudas");
    assert_eq!(dialog.selected_layout.as_deref(), Some("Bermudas"));
    assert!(preview.a7t.ends_with("Moderate/Bermudas.a7t"));
    assert!(matches!(
        dialog.choose_layout(&layout, "moderate"),
        Err(WorldMapError::Invalid(_))
    ));
    dialog
        .set_region(&layout, SessionRegion::Arctic)
        .expect("region");
    assert_eq!(dialog.layouts.len(), 4);
    assert!(dialog.selected_layout.is_none());
    dialog.traders[0] = true;
    dialog.traders[5] = true;
    dialog.keyboard_shortcut = "Keypad 9".to_owned();
    let selection = dialog.selection();
    assert_eq!(selection.region, SessionRegion::Arctic);
    assert_eq!(selection.traders, [true, false, false, false, false, true]);
    assert_eq!(selection.keyboard_shortcut, "Keypad 9");
    assert_eq!(selection.layout, None);
    dialog.randomize(&catalog, &[dialog.name.clone()], 5);
    assert_ne!(dialog.name, "");
    assert!(dialog.validate_name().is_ok());

    // SessionRegion mapping (including the Enbesa template fix).
    assert_eq!(SessionRegion::Moderate.template_name(), "SessionModerate");
    assert_eq!(
        SessionRegion::Colony01.template_name(),
        "SessionSouthAmerica"
    );
    assert_eq!(SessionRegion::Arctic.template_name(), "SessionArctic");
    assert_eq!(
        SessionRegion::Africa.template_name(),
        "SessionSouthAmerica",
        "retail Enbesa session 112132 uses SessionSouthAmerica, not SessionModerate"
    );
    assert_eq!(SessionRegion::Africa.region_asset_guid(), Some("114327"));
    assert_eq!(SessionRegion::Arctic.region_asset_guid(), Some("160001"));
    assert_eq!(SessionRegion::Moderate.region_asset_guid(), None);
    assert_eq!(
        SessionRegion::Africa.world_map_asset(),
        "data/graphics/ui/3d_objects/world_map/clickable_africa_01.cfg"
    );
    assert_eq!(
        SessionRegion::parse("Colony01"),
        Some(SessionRegion::Colony01)
    );
    assert_eq!(SessionRegion::parse("nonsense"), None);
    assert_eq!(SessionRegion::from_index(3), Some(SessionRegion::Africa));
    assert_eq!(SessionRegion::from_index(4), None);
    assert_eq!(SessionRegion::ALL.len(), 4);
    // Trader table used for FixedPreplacedParticipants.
    assert_eq!(SESSION_TRADERS.len(), 6);
    assert_eq!(SESSION_TRADERS[0].id, "Third_party_02_Blake");
    assert_eq!(SESSION_TRADERS[2].id, "Third_party_08_Kahina");
}

#[test]
fn menu_flags_crop_and_base_session_fallbacks() {
    let menu = session_menu_items(2);
    assert_eq!(menu.len(), 6);
    assert_eq!(menu[0].action, SessionMenuAction::AddModerate);
    assert_eq!(menu[0].label, "Add Old World session here...");
    assert_eq!(menu[0].icon, Some("flag_moderate.bmp"));
    assert!(menu[0].enabled);
    assert_eq!(menu[3].action, SessionMenuAction::AddAfrica);
    assert!(
        !menu[3].enabled,
        "the Enbesian menu entry is disabled in the original"
    );
    assert_eq!(menu[1].icon, Some("flag_colony01.bmp"));
    assert_eq!(menu[2].icon, Some("flag_arctic.bmp"));
    assert!(session_menu_items(0).is_empty());
    assert!(session_menu_items(3).is_empty());

    assert_eq!(flag_icon_for_region("Moderate"), "flag_moderate.bmp");
    assert_eq!(flag_icon_for_region("olony"), "flag.bmp");
    assert_eq!(flag_icon_for_session("180023", None), "flag_moderate.bmp");
    assert_eq!(flag_icon_for_session("110934", None), "flag_moderate.bmp");
    assert_eq!(flag_icon_for_session("180045", None), "flag_arctic.bmp");
    assert_eq!(flag_icon_for_session("180025", None), "flag_colony01.bmp");
    assert_eq!(flag_icon_for_session("112132", None), "flag_africa.bmp");
    assert_eq!(flag_icon_for_session("1999807000", None), "flag.bmp");
    // A region from GETSESSIONREGION wins over the base-session fallback.
    assert_eq!(
        flag_icon_for_session("180023", Some("Arctic")),
        "flag_arctic.bmp"
    );
    assert_eq!(
        flag_icon_for_session("1999807000", Some("Moderate")),
        "flag_moderate.bmp"
    );
    assert_eq!(BASE_SESSION_REGIONS.len(), 5);

    let crop = session_shot_crop(2560.0, 1440.0);
    assert_eq!(
        (crop.left, crop.top, crop.right, crop.bottom),
        (0.0, 1086.0, 310.0, 1386.0)
    );
    assert_eq!((crop.width, crop.height), (310.0, 300.0));
    assert_eq!((crop.target_width, crop.target_height), (268, 268));
    let scaled = session_shot_crop(1920.0, 1080.0);
    assert!((scaled.top - 814.5).abs() < 1e-9);
    assert!((scaled.right - 232.5).abs() < 1e-9);
    assert!((scaled.height - 225.0).abs() < 1e-9);

    // GETSESSIONREGION on a synthetic asset: session -> MapTemplate -> region.
    let asset = Document::parse(
        r#"<ModOps>
          <ModOp Type="addNextSibling" GUID="180014"><Asset><Template>SessionModerate</Template><Values>
            <Standard><GUID>1999807000</GUID></Standard>
            <Session><MapTemplate>1999807001</MapTemplate></Session>
          </Values></Asset></ModOp>
          <ModOp Type="addNextSibling" GUID="110933"><Asset><Template>MapTemplate</Template><Values>
            <Standard><GUID>1999807001</GUID></Standard>
            <MapTemplate><TemplateRegion>Arctic</TemplateRegion></MapTemplate>
          </Values></Asset></ModOp>
        </ModOps>"#,
    )
    .expect("asset");
    assert_eq!(
        get_session_region(&asset, "1999807000").expect("region"),
        Some("Arctic".to_owned())
    );
    assert_eq!(get_session_region(&asset, "180023").expect("base"), None);
    assert!(matches!(
        get_session_region(&asset, "not-a-guid"),
        Err(WorldMapError::Invalid(_))
    ));
}

#[test]
fn alien_session_detection_and_disable_rename_only_mods_with_session_maps() {
    let temp = tempfile::tempdir().expect("tempdir");
    let game = temp.path().join("game");
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("res/Sessions")).expect("app dirs");
    let layout = WorldMapLayout::new(&game, &app);
    let mods = layout.mods_dir();
    fs::create_dir_all(&mods).expect("mods");
    let fc_rel = Path::new("data/graphics/ui/3d_objects/world_map/world_map_01.fc");
    for name in [
        "[Sessions] ModTool",
        "OtherSession",
        "NoMaps",
        "-Disabled",
        ".hidden",
    ] {
        let dir = mods.join(name);
        fs::create_dir_all(dir.join("data/graphics/ui/3d_objects/world_map")).expect("fc dir");
        fs::write(dir.join(fc_rel), b"<DummyRoot></DummyRoot>").expect("fc");
    }
    fs::write(mods.join("ordinary.txt"), b"not a folder").expect("file");
    fs::create_dir_all(mods.join("OtherSession/data/sessions/maps/other")).expect("maps");
    fs::write(
        mods.join("OtherSession/data/sessions/maps/other/other.a7t"),
        b"a7t",
    )
    .expect("a7t");
    fs::create_dir_all(mods.join("NoMaps/data/sessions/maps/empty")).expect("empty maps");

    let found = find_alien_sessions(&layout).expect("find");
    assert_eq!(found, vec!["NoMaps".to_owned(), "OtherSession".to_owned()]);

    // Existing target makes the disabler pick the next free `-name.NNNN`.
    fs::create_dir_all(mods.join("-OtherSession")).expect("existing disabled");
    let report = disable_alien_sessions(&layout, &found).expect("disable");
    assert_eq!(
        report.moved,
        vec![("OtherSession".to_owned(), "-OtherSession.0001".to_owned())]
    );
    assert_eq!(
        report.skipped_without_session_maps,
        vec!["NoMaps".to_owned()]
    );
    assert!(mods.join("-OtherSession.0001").is_dir());
    assert!(!mods.join("OtherSession").exists());
    // NoMaps still present because it has no session maps.
    assert!(mods.join("NoMaps").is_dir());
    // The sessions mod itself, disabled/hidden folders and plain files are
    // never listed.
    // NoMaps stays enabled because it has no session maps to disable.
    assert_eq!(
        find_alien_sessions(&layout).expect("find again"),
        vec!["NoMaps".to_owned()]
    );
    assert!(matches!(
        disable_alien_sessions(&layout, &["../OtherSession".to_owned()]),
        Err(WorldMapError::Invalid(_))
    ));
    // A missing mods directory is harmless.
    let missing = WorldMapLayout::new(temp.path().join("no-game"), &app);
    assert!(find_alien_sessions(&missing).expect("missing").is_empty());
}

// ---------------------------------------------------------------------------
// Real editor: open/model/connections
// ---------------------------------------------------------------------------

#[test]
fn real_editor_open_loads_dummies_splines_flags_and_connections() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real world-map editor test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    assert_eq!(editor.sessions().len(), 21);
    assert_eq!(editor.model.splines.len(), 85);
    assert_eq!(
        session_names(&editor).first().map(String::as_str),
        Some("180025")
    );
    assert_eq!(editor.sessions()[0].x, "16.128237");
    assert_eq!(editor.sessions()[0].z, "10.544896");
    assert!(editor.sessions()[0].known);
    assert!(!editor.sessions()[0].custom);
    let old = editor
        .sessions()
        .iter()
        .find(|row| row.guid == "180023")
        .expect("180023");
    assert_eq!(old.display_name, "Old World");
    assert_eq!((old.x.as_str(), old.z.as_str()), ("-0.795442", "-0.343082"));
    let other = editor
        .sessions()
        .iter()
        .find(|row| row.guid == "800384")
        .expect("800384");
    assert!(!other.known, "800384 has no name in the base dictionary");
    assert_eq!(other.display_name, "800384");

    // GETSESSIONREGION returns None for base sessions (no ModOp in the mod
    // asset); flag icons use the legacy fallback map.
    assert_eq!(editor.session_region("180023").expect("region"), None);
    assert_eq!(editor.flag_icon("180023"), "flag_moderate.bmp");
    assert_eq!(editor.flag_icon("180045"), "flag_arctic.bmp");
    assert_eq!(editor.flag_icon("180025"), "flag_colony01.bmp");
    assert_eq!(editor.flag_icon("112132"), "flag_africa.bmp");
    assert_eq!(editor.flag_icon("800384"), "flag.bmp");
    assert!(!editor.replace_trelawney);
    assert!(editor.auto_reverse && editor.reduce_splines);
    assert!(!editor.show_all && !editor.show_other);
    assert_eq!(editor.selected_session, None);
    assert!(editor.connections(false).is_empty());

    // REFRESHCONNECTS filters: selected 180023 with auto-reverse -> routes that
    // start there and whose endpoints are both named.
    let rows = editor.select_session(Some("180023"));
    let names: Vec<_> = rows.iter().map(|row| row.spline_name.clone()).collect();
    assert_eq!(
        names,
        vec![
            "180023_110934".to_owned(),
            "180023_112132".to_owned(),
            "180023_180025".to_owned(),
            "180023_180045".to_owned(),
        ],
        "only named destinations remain without Show other"
    );
    assert!(rows.iter().all(|row| !row.missing_approximation));
    assert_eq!(rows[0].from_name, "Old World");
    assert_eq!(rows[0].to_name, "Cape Trelawney");

    // Turning auto-reverse off adds incoming routes; Show other adds the
    // unnamed base/expedition sessions; Show all lists every spline.
    editor.auto_reverse = false;
    let incoming = editor.connections(false);
    assert!(
        incoming
            .iter()
            .any(|row| row.spline_name == "110934_180023")
    );
    assert!(
        incoming
            .iter()
            .any(|row| row.spline_name == "180025_180023")
    );
    assert_eq!(incoming.len(), 8);
    editor.show_other = true;
    editor.auto_reverse = true;
    let with_other = editor.connections(true);
    assert_eq!(with_other.len(), 17, "17 outgoing routes from 180023");
    assert!(with_other.iter().all(|row| !row.missing_approximation));
    editor.show_all = true;
    let all = editor.connections(true);
    assert_eq!(all.len(), 85);
    assert!(all.iter().all(|row| row.from_guid != row.to_guid));

    // With all sessions named, GETSPLINESNUM counts every spline key.
    editor.set_base_names(all_names(&editor));
    editor.reload_model().expect("reload names");
    assert_eq!(get_splines_num(&editor.model), 85);
    assert!(editor.reload_model().is_ok());

    // Selecting a connection loads its approximation points (no reduction for
    // a short route in the fixture is expected to be visible via the count).
    let loaded = editor
        .select_connection("180023", "180025")
        .expect("select connection");
    assert_eq!(loaded.spline_name, "180023_180025");
    assert!(!loaded.points.is_empty());
    assert_eq!(loaded.reduced, loaded.original_count > 64);
    assert_eq!(loaded.points.len(), editor.route.len());
    assert!(editor.route.len() <= 64);
    assert_eq!(editor.selected_route_point, None);
    assert!(editor.select_connection("180023", "999999").is_err());
    // The working XML is removed by a clean close and the original .fc is
    // preserved byte-for-byte when there were no changes.
    let fc_before = fs::read(layout.fc_path()).expect("fc");
    let close = editor.close(false).expect("close");
    assert!(!close.saved && !close.restored);
    assert!(close.xml_removed);
    assert!(!layout.xml_path().exists());
    assert_eq!(fs::read(layout.fc_path()).expect("fc after"), fc_before);
    assert!(layout.fc_backup_path().is_file());
}

// ---------------------------------------------------------------------------
// Real editor: route edit / save / auto-reverse fix
// ---------------------------------------------------------------------------

#[test]
fn real_editor_route_save_creates_missing_reverse_spline_and_round_trips() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real route-save test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    editor.set_base_names(all_names(&editor));
    editor.reload_model().expect("reload");
    let spline_names: BTreeSet<String> = editor
        .model
        .splines
        .iter()
        .map(|spline| spline.name.clone())
        .collect();
    // Pick a one-directional route from 180023.
    let asymmetric = editor
        .model
        .splines
        .iter()
        .find(|spline| {
            spline.from_guid == "180023"
                && !spline_names.contains(&format!("{}_{}", spline.to_guid, spline.from_guid))
        })
        .expect("a one-directional route exists");
    let from = "180023".to_owned();
    let to = asymmetric.to_guid.clone();
    assert!(!spline_names.contains(&format!("{to}_180023")));
    let id_before = select(&read_xml(&layout.xml_path()), "//IdCounter");
    let mapping_before = select(
        &read_xml(&layout.xml_path()),
        &format!("//SplineData/v[Name='180023_{to}']/ApproximationMapping"),
    );

    // Load the route, replace its points, and save with auto-reverse on.
    let loaded = editor.select_connection(&from, &to).expect("load route");
    assert!(!loaded.points.is_empty());
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("1.000000", "2.000000"),
        modtool_features::worldmap::RoutePoint::new("3.500000", "-4.250000"),
        modtool_features::worldmap::RoutePoint::new("-5.000000", "6.000000"),
    ];
    editor.selected_route_point = Some(1);
    let report = editor.save_route(&from, &to).expect("save route");
    assert!(report.auto_reverse);
    assert!(
        report.reverse_created,
        "the missing reverse spline is created"
    );
    assert!(report.forward_updated && report.reverse_updated);
    assert_eq!(report.points_written, 3);
    assert_eq!(report.control_points_appended, 6);
    assert_eq!(report.approximation_points_appended, 3 + 3);
    assert_eq!(report.forward_name, format!("180023_{to}"));
    assert_eq!(report.reverse_name, format!("{to}_180023"));

    let doc = read_xml(&layout.xml_path());
    assert_eq!(
        modtool_features::research::xml_select_values(&doc, "//SplineData/k")
            .expect("keys")
            .expect("some"),
        editor
            .model
            .splines
            .iter()
            .map(|spline| spline.name.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc,
            &format!("//SplineData/v[Name='180023_{to}']/ApproximationPoints/i/x")
        )
        .expect("forward x"),
        Some(vec![
            "1.000000".to_owned(),
            "3.500000".to_owned(),
            "-5.000000".to_owned()
        ])
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc,
            &format!("//SplineData/v[Name='{to}_180023']/ApproximationPoints/i/x")
        )
        .expect("reverse x"),
        Some(vec![
            "-5.000000".to_owned(),
            "3.500000".to_owned(),
            "1.000000".to_owned()
        ])
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc,
            &format!("//SplineData/v[Name='{to}_180023']/ControlPoints/i/x")
        )
        .expect("reverse control x"),
        Some(vec![
            "-5.000000".to_owned(),
            "3.500000".to_owned(),
            "1.000000".to_owned()
        ])
    );
    let reverse_y = modtool_features::research::xml_select_values(
        &doc,
        &format!("//SplineData/v[Name='{to}_180023']/ApproximationPoints/i/y"),
    )
    .expect("reverse y")
    .expect("some");
    assert!(
        reverse_y.iter().all(|value| value == "-0.181641"),
        "BTSAVE hard-codes the spline y"
    );
    // The new reverse record got the next Id and IdCounter was advanced.
    let id_after = select(&doc, "//IdCounter");
    assert_eq!(
        id_after.parse::<i64>().unwrap(),
        id_before.parse::<i64>().unwrap() + 1
    );
    assert_eq!(
        select(&doc, &format!("//SplineData/v[Name='{to}_180023']/Id")),
        id_after
    );
    // The reverse k/v pair is appended after the existing records.
    let keys = modtool_features::research::xml_select_values(&doc, "//SplineData/k")
        .expect("keys")
        .expect("some");
    assert_eq!(
        keys.last().map(String::as_str),
        Some(format!("{to}_180023").as_str())
    );
    // ApproximationMapping of the forward spline is preserved verbatim.
    assert_eq!(
        select(
            &doc,
            &format!("//SplineData/v[Name='180023_{to}']/ApproximationMapping")
        ),
        mapping_before
    );

    // A symmetric route does not create a reverse record.
    let symmetric = editor
        .model
        .splines
        .iter()
        .find(|spline| spline.from_guid == "180023" && spline_names.contains("180025_180023"))
        .map(|spline| spline.to_guid.clone())
        .unwrap_or_else(|| "180025".to_owned());
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("0.000000", "0.000000"),
        modtool_features::worldmap::RoutePoint::new("2.000000", "3.000000"),
    ];
    let symmetric_report = editor
        .save_route("180023", &symmetric)
        .expect("symmetric save");
    assert!(!symmetric_report.reverse_created);
    assert!(symmetric_report.forward_updated && symmetric_report.reverse_updated);
    assert_eq!(symmetric_report.reverse_name, format!("{symmetric}_180023"));

    // Auto-reverse off updates only the forward spline and creates nothing.
    let another_asymmetric =
        editor
            .model
            .splines
            .iter()
            .filter(|spline| {
                spline.from_guid == "180023"
                    && spline.to_guid != symmetric
                    && spline.to_guid != to
                    && !spline_names.contains(&format!("{}_{}", spline.to_guid, spline.from_guid))
                    && !editor.model.splines.iter().any(|other| {
                        other.name == format!("{}_{}", spline.to_guid, spline.from_guid)
                    })
            })
            .map(|spline| spline.to_guid.clone())
            .next()
            .expect("another asymmetric route");
    editor.auto_reverse = false;
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("0.5", "0.5"),
        modtool_features::worldmap::RoutePoint::new("1.5", "1.5"),
    ];
    let forward_only = editor
        .save_route("180023", &another_asymmetric)
        .expect("forward-only save");
    assert!(!forward_only.auto_reverse);
    assert!(!forward_only.reverse_created);
    assert!(forward_only.forward_updated);
    assert!(!forward_only.reverse_updated);
    let doc = read_xml(&layout.xml_path());
    assert!(
        xml_select_value(
            &doc,
            &format!("//SplineData/v[Name='{another_asymmetric}_180023']")
        )
        .expect("select")
        .is_none()
    );

    // Save errors: empty route, missing spline, self route, malformed point.
    editor.route.clear();
    assert!(matches!(
        editor.save_route("180023", &symmetric),
        Err(WorldMapError::Invalid(_))
    ));
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("0", "0"),
        modtool_features::worldmap::RoutePoint::new("1", "1"),
    ];
    assert!(matches!(
        editor.save_route("180023", "999999"),
        Err(WorldMapError::SplineNotFound(_))
    ));
    assert!(matches!(
        editor.save_route("180023", "180023"),
        Err(WorldMapError::Invalid(_))
    ));
    editor.route = vec![modtool_features::worldmap::RoutePoint::new("NaN", "0")];
    assert!(matches!(
        editor.save_route("180023", &symmetric),
        Err(WorldMapError::InvalidCoordinate { .. })
    ));

    // Close with save converts the XML back to .fc; re-converting it shows the
    // edited forward/reverse splines persisted.
    editor.auto_reverse = true;
    editor.route = vec![
        modtool_features::worldmap::RoutePoint::new("1.000000", "2.000000"),
        modtool_features::worldmap::RoutePoint::new("3.500000", "-4.250000"),
        modtool_features::worldmap::RoutePoint::new("-5.000000", "6.000000"),
    ];
    editor.save_route("180023", &to).expect("save before close");
    let close = editor.close(true).expect("close save");
    assert!(close.saved);
    assert!(close.xml_removed);
    assert!(!layout.xml_path().exists());
    let fc_bytes = fs::read(layout.fc_path()).expect("fc");
    let xml_again = fc_to_xml_bytes(&fc_bytes).expect("fc -> xml");
    let doc_again = Document::parse_bytes(&xml_again).expect("parse");
    assert_eq!(
        modtool_features::research::xml_select_values(
            &doc_again,
            &format!("//SplineData/v[Name='{to}_180023']/ApproximationPoints/i/x")
        )
        .expect("reverse x"),
        Some(vec![
            "-5.000000".to_owned(),
            "3.500000".to_owned(),
            "1.000000".to_owned()
        ])
    );
    let keys_again = modtool_features::research::xml_select_values(&doc_again, "//SplineData/k")
        .expect("keys")
        .expect("some");
    assert!(keys_again.contains(&format!("{to}_180023")));
}

// ---------------------------------------------------------------------------
// Real editor: add / rename / delete session cycle
// ---------------------------------------------------------------------------

#[test]
fn real_editor_add_rename_delete_session_full_cycle() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping real session cycle test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    let original_groups = 21usize;
    let original_keys = 85usize;
    assert_eq!(editor.sessions().len(), original_groups);
    assert_eq!(editor.model.splines.len(), original_keys);

    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Test Colony".to_owned(),
        region: SessionRegion::Moderate,
        traders: [true, false, true, false, false, false],
        keyboard_shortcut: "Keypad 9".to_owned(),
        layout: Some("Bermudas".to_owned()),
    };
    let added = editor
        .add_session(&mut registry, MapPixel::new(500, 400), &selection)
        .expect("add session");
    assert_eq!(added.guid, SESSION_GUID_BASE.to_string());
    assert_eq!(added.clean_name, "test_colony");
    assert_eq!(added.world_x, "4.705882");
    assert_eq!(added.world_z, "-4.000000");
    assert_eq!(added.world_map.groups_appended, 1);
    assert!(added.world_map.spline_clones_appended >= 1);
    assert!(added.world_map.reverse_pairs_added >= 2);
    assert_eq!(added.session.session_guid, added.guid);
    assert_eq!(
        editor.selected_session.as_deref(),
        Some(added.guid.as_str())
    );
    assert_eq!(registry.len(), 6, "session + five auxiliary GUIDs");

    let guid = added.guid.clone();
    let template_guid = "1999807001";
    let trading_bg = "1999807002";
    let trading_icon = "1999807003";
    let worldmap_bg = "1999807004";
    let keymap = "1999807005";

    // Files: selected layout (Bermudas), UI images.
    let session_dir = layout
        .session_mod_dir()
        .join("data/sessions/maps/test_colony");
    assert_eq!(
        fs::read(session_dir.join("test_colony.a7t")).expect("a7t"),
        fs::read(layout.res_sessions_dir().join("Moderate/Bermudas.a7t")).expect("src a7t")
    );
    assert_eq!(
        fs::read(session_dir.join("test_colony.a7te")).expect("a7te"),
        fs::read(layout.res_sessions_dir().join("Moderate/Bermudas.a7te")).expect("src a7te")
    );
    assert_eq!(
        fs::read(session_dir.join("test_colony.a7tinfo")).expect("a7tinfo"),
        fs::read(layout.res_sessions_dir().join("Moderate/Bermudas.a7tinfo")).expect("src a7tinfo")
    );
    for (source, destination) in [
        ("bg_worldcard.png", "bg_worldcard_test_colony.png"),
        ("icon.png", "test_colony.png"),
        ("session_btn.png", "session_btn_test_colony.png"),
    ] {
        assert_eq!(
            fs::read(
                layout
                    .session_mod_dir()
                    .join("data/modgraphics")
                    .join(destination)
            )
            .expect("icon"),
            fs::read(
                layout
                    .res_sessions_dir()
                    .join("Moderate_ui/modgraphics")
                    .join(source)
            )
            .expect("source icon")
        );
    }
    // The res folder must not be mutated by the layout selection.
    assert!(
        !layout
            .res_sessions_dir()
            .join("Moderate/Bermudas.a7tinfo")
            .starts_with(layout.res_sessions_dir().join("Moderate/Moderate"))
    );
    assert!(
        layout
            .res_sessions_dir()
            .join("Moderate/Bermudas.png")
            .is_file()
    );

    // Assets.
    let asset_path = layout.asset_path();
    let asset = read_xml(&asset_path);
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp/Asset/Values[Standard/GUID=\"{guid}\"]/Asset/../..")
        ),
        ""
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Template")
        ),
        "SessionModerate"
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Standard/Name")
        ),
        "session_name"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/MapTemplate"
            )
        ),
        template_guid
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/WorldMapAsset"
            )
        ),
        "data/graphics/ui/3d_objects/world_map/clickable_moderate_01.cfg"
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/ModTool/UsedGUIDs")
        ),
        format!("{template_guid};{trading_bg};{trading_icon};{worldmap_bg};{keymap}")
    );
    // TransferData of the new session: one item per known existing session
    // (base names = 5), with the legacy duration/direction.
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item"
            )
        ),
        5
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item[Session='180023']/Duration"
            )
        ),
        get_duration(-0.795_442, 4.705_882, -0.343_082, -4.0).to_string()
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item[Session='180023']/Direction"
            )
        ),
        get_direction(4.705_882, -0.795_442, -4.0, -0.343_082)
    );
    // Every known existing session got a forwarding TransferData item.
    for peer in ["180023", "180025", "180045", "112132", "110934"] {
        assert_eq!(
            select(
                &asset,
                &format!("//ModOp[@Type='add'][@GUID='{peer}']/Item/Session")
            ),
            guid,
            "peer {peer} should point at the new session"
        );
        assert_eq!(
            select(
                &asset,
                &format!("//ModOp[@Type='add'][@GUID='{peer}']/Item/Direction")
            ),
            get_direction(peer_x(peer), 4.705_882, peer_z(peer), -4.0),
            "peer {peer} forward direction"
        );
    }

    // Icons, lists, key binding, session switch.
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501683']/Asset/Values/Standard/GUID"
        ),
        trading_bg
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501683']/Asset/Values/Standard/Name"
        ),
        "Test Colony Background"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501683']/Asset/Values/Standard/IconFilename"
        ),
        "data/modgraphics/session_btn_test_colony.png"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='addNextSibling'][@GUID='501342']/Asset/Values/Standard/Name"
        ),
        "Test Colony Icon"
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='501680']/Item/Text"),
        keymap
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='180036']/Item/Session"),
        guid
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='500927']/Item/Icon"),
        "data/ui/2kimages/main/icons/icon_session_test_colony.png"
    );
    // MapTemplate asset.
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Template")
        ),
        "MapTemplate"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/TemplateFilename"
            )
        ),
        "mods/[Sessions] ModTool/data/sessions/maps/test_colony/test_colony.a7t"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/TemplateRegion"
            )
        ),
        "Moderate"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/TemplateMapType"
            )
        ),
        "Corners"
    );
    assert_eq!(
        modtool_features::research::xml_select_values(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]/Asset/Values/MapTemplate/FixedPreplacedParticipants/Item/ParticipantID")
        )
        .expect("participants"),
        Some(vec![
            "Third_party_02_Blake".to_owned(),
            "Third_party_08_Kahina".to_owned()
        ])
    );
    // Key binding.
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='add'][@GUID='2001271']/Item/DefaultKey"
        ),
        "Keypad 9"
    );
    assert_eq!(
        select(&asset, "//ModOp[@Type='add'][@GUID='2001271']/Item/Command"),
        format!("TextSources.TextSourceRoots.Interface.JumpToSession({guid})")
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[@Type='add'][@GUID='2001271']/Item/Identifier"
        ),
        guid
    );
    // Session switch only includes custom sessions (the new one).
    assert_eq!(asset_modop_count(&asset, "//ModOp[@GUID=\"140011\"]"), 1);
    assert_eq!(
        select(&asset, "//ModOp[@GUID=\"140011\"]/Item/LeavingSession"),
        guid
    );
    assert_eq!(
        select(&asset, "//ModOp[@GUID=\"140011\"]/Item/LoadedGood"),
        "535"
    );
    assert_eq!(
        select(&asset, "//ModOp[@GUID=\"140011\"]/Item/UpgradedGood"),
        "2524"
    );

    // Texts in all 13 languages.
    for language in [
        "german",
        "english",
        "brazilian",
        "chinese",
        "french",
        "italian",
        "japanese",
        "korean",
        "polish",
        "portuguese",
        "spanish",
        "taiwanese",
        "russian",
    ] {
        let text_doc = read_xml(&layout.texts_path(language));
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{guid}']/Text")),
            "Test Colony",
            "session label in {language}"
        );
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{keymap}']/Text")),
            "\"Test Colony\" betreten",
            "key-binding label in {language}"
        );
    }

    // World map: group, dummy, spline clones and reverse placeholders.
    let map = read_xml(&layout.xml_path());
    assert_eq!(
        asset_modop_count(&map, "//DummyRoot/Groups/i"),
        original_groups + 1
    );
    assert_eq!(
        select(
            &map,
            &format!("//DummyRoot/Groups/i[Name='{guid}']/Dummies/i/Name")
        ),
        format!("{guid}_0")
    );
    assert_eq!(
        select(
            &map,
            &format!("//DummyRoot/Groups/i[Name='{guid}']/Dummies/i/Position/x")
        ),
        "4.705882"
    );
    assert_eq!(
        select(
            &map,
            &format!("//DummyRoot/Groups/i[Name='{guid}']/Dummies/i/Position/z")
        ),
        "-4.000000"
    );
    let keys = modtool_features::research::xml_select_values(&map, "//SplineData/k")
        .expect("keys")
        .expect("some");
    assert!(keys.contains(&format!("{guid}_180023")));
    assert!(keys.contains(&format!("180023_{guid}")));
    assert!(keys.iter().any(|key| key == &format!("{guid}_800390")));
    assert!(keys.iter().any(|key| key == &format!("180023_{guid}")));
    // The cloned records are empty placeholders (C# strips <i> descendants).
    assert!(
        xml_select_value(
            &map,
            &format!("//SplineData/v[Name='{guid}_800390']/ApproximationPoints/i")
        )
        .expect("select")
        .is_none()
    );

    // Editor model and connections include the new custom session.
    assert_eq!(editor.sessions().len(), original_groups + 1);
    let row = editor
        .sessions()
        .iter()
        .find(|row| row.guid == guid)
        .expect("new row");
    assert_eq!(row.display_name, "Test Colony");
    assert!(row.known && row.custom);
    assert_eq!(
        editor.session_region(&guid).expect("region"),
        Some("Moderate".to_owned())
    );
    assert_eq!(editor.flag_icon(&guid), "flag_moderate.bmp");
    let rows = editor.connections(true);
    assert!(
        rows.iter()
            .any(|row| row.spline_name == format!("{guid}_180023")),
        "new session has a placeholder link to the Old World"
    );
    assert!(
        rows.iter()
            .filter(|row| row.spline_name.starts_with(&format!("{guid}_")))
            .all(|row| row.missing_approximation),
        "cloned placeholder splines have no approximation points"
    );

    // Rename: both labels are updated in every language; file paths stay.
    let report = editor
        .rename_session(&guid, "Renamed Colony")
        .expect("rename");
    assert_eq!(report.old_name, "Test Colony");
    assert_eq!(report.new_name, "Renamed Colony");
    assert_eq!(report.clean_name, "renamed_colony");
    assert_eq!(report.keymap_guid.as_deref(), Some(keymap));
    for language in ["german", "english", "russian"] {
        let text_doc = read_xml(&layout.texts_path(language));
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{guid}']/Text")),
            "Renamed Colony"
        );
        assert_eq!(
            select(&text_doc, &format!("//ModOp/Text[GUID='{keymap}']/Text")),
            "\"Renamed Colony\" betreten"
        );
    }
    let renamed = editor
        .sessions()
        .iter()
        .find(|row| row.guid == guid)
        .expect("row");
    assert_eq!(renamed.display_name, "Renamed Colony");
    assert!(session_dir.join("test_colony.a7t").is_file());
    assert!(
        !layout
            .session_mod_dir()
            .join("data/sessions/maps/renamed_colony")
            .exists()
    );
    // Duplicate / blank / base-session names are rejected.
    assert!(matches!(
        editor.rename_session(&guid, "Old World"),
        Err(WorldMapError::DuplicateSessionName(_))
    ));
    assert!(matches!(
        editor.rename_session(&guid, "???"),
        Err(WorldMapError::Invalid(_))
    ));
    assert!(matches!(
        editor.rename_session("180023", "Nope"),
        Err(WorldMapError::NotCustomSession(_))
    ));

    // Delete the renamed session: files, ModOps and texts must all go.
    // The WORLDMAPPER handler also removes obsolete `mods/[Session] <clean>`
    // folders using the current display name.
    let legacy_mod = layout.mods_dir().join("[Session] renamed_colony");
    fs::create_dir_all(&legacy_mod).expect("legacy mod");
    fs::write(legacy_mod.join("modinfo.json"), b"{}").expect("legacy mod file");
    let deleted = editor.delete_session(&guid).expect("delete");
    assert!(deleted.world_map.groups_removed >= 1);
    assert!(deleted.world_map.splines_removed >= 2);
    assert!(deleted.session.removed_modops >= 10);
    assert_eq!(deleted.removed_legacy_mods, vec![legacy_mod.clone()]);
    assert!(!legacy_mod.exists());
    assert!(
        deleted
            .session
            .removed_files
            .iter()
            .any(|path| path.ends_with("test_colony.a7t"))
    );
    assert!(!session_dir.join("test_colony.a7t").exists());
    assert!(
        !layout
            .session_mod_dir()
            .join("data/modgraphics/test_colony.png")
            .exists()
    );
    let asset = read_xml(&asset_path);
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]")
        ),
        0
    );
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{template_guid}\"]")
        ),
        0
    );
    for related in [trading_bg, trading_icon, worldmap_bg] {
        assert_eq!(
            asset_modop_count(
                &asset,
                &format!("//ModOp[Asset/Values/Standard/GUID=\"{related}\"]")
            ),
            0
        );
    }
    assert!(
        xml_select_value(&asset, &format!("//ModOp[Item/Session='{guid}']"))
            .expect("select")
            .is_none()
    );
    assert!(
        xml_select_value(&asset, &format!("//ModOp[Item/Text='{keymap}']"))
            .expect("select")
            .is_none()
    );
    assert!(
        xml_select_value(&asset, "//ModOp[@GUID=\"140011\"]")
            .expect("select")
            .is_none()
    );
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]")
        ),
        0
    );
    for language in ["german", "english", "russian"] {
        let text_doc = read_xml(&layout.texts_path(language));
        assert!(
            xml_select_value(&text_doc, &format!("//ModOp/Text[GUID='{guid}']"))
                .expect("select")
                .is_none()
        );
        assert!(
            xml_select_value(&text_doc, &format!("//ModOp/Text[GUID='{keymap}']"))
                .expect("select")
                .is_none()
        );
    }
    let map = read_xml(&layout.xml_path());
    assert_eq!(
        asset_modop_count(&map, "//DummyRoot/Groups/i"),
        original_groups
    );
    assert_eq!(asset_modop_count(&map, "//SplineData/k"), original_keys);
    assert!(
        !keys_after_delete(&map)
            .iter()
            .any(|key| key.contains(&guid))
    );
    assert_eq!(editor.sessions().len(), original_groups);
    assert_eq!(editor.selected_session, None);
    assert!(editor.connections(true).is_empty());
    // Base-game sessions cannot be deleted.
    assert!(matches!(
        editor.delete_session("180023"),
        Err(WorldMapError::NotCustomSession(_))
    ));

    // Close with save persists the deleted state into the .fc.
    let close = editor.close(true).expect("close");
    assert!(close.saved);
    let xml_again = fc_to_xml_bytes(&fs::read(layout.fc_path()).expect("fc")).expect("fc->xml");
    let doc_again = Document::parse_bytes(&xml_again).expect("parse");
    assert_eq!(
        asset_modop_count(&doc_again, "//DummyRoot/Groups/i"),
        original_groups
    );
    assert_eq!(
        asset_modop_count(&doc_again, "//SplineData/k"),
        original_keys
    );
}

fn keys_after_delete(doc: &Document) -> Vec<String> {
    modtool_features::research::xml_select_values(doc, "//SplineData/k")
        .expect("keys")
        .unwrap_or_default()
}

fn peer_x(guid: &str) -> f64 {
    match guid {
        "180023" => -0.795_442,
        "180025" => 16.128_237,
        "180045" => 14.212_831,
        "112132" => -8.238_844,
        "110934" => -6.076_108,
        other => panic!("unexpected peer {other}"),
    }
}

fn peer_z(guid: &str) -> f64 {
    match guid {
        "180023" => -0.343_082,
        "180025" => 10.544_896,
        "180045" => -17.091_898,
        "112132" => 14.513_391,
        "110934" => 3.003_687,
        other => panic!("unexpected peer {other}"),
    }
}

// ---------------------------------------------------------------------------
// Real editor: Crown Falls replacement and reset
// ---------------------------------------------------------------------------

#[test]
fn real_editor_trelawney_toggle_and_reset_all_custom_sessions() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping trelawney/reset test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    assert!(!editor.replace_trelawney);
    let enabled = editor.set_replace_trelawney(true).expect("enable");
    assert!(enabled.enabled && enabled.modop_appended);
    assert_eq!(enabled.copied_files.len(), 3);
    let asset = read_xml(&layout.asset_path());
    assert_eq!(
        select(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Template"
        ),
        "MapTemplate"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Values/MapTemplate/TemplateRegion"
        ),
        "Moderate"
    );
    assert_eq!(
        select(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Values/MapTemplate/TemplateFilename"
        ),
        "mods/[Sessions] ModTool/data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/moderate_c_01.a7t"
    );
    let trelawney_dir = layout
        .session_mod_dir()
        .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01");
    assert!(trelawney_dir.join("moderate_c_01.a7t").is_file());
    assert!(editor.replace_trelawney);

    // Disabling removes the dlc01 tree and the ModOp.
    let disabled = editor.set_replace_trelawney(false).expect("disable");
    assert!(!disabled.enabled);
    assert!(!trelawney_dir.exists());
    let asset = read_xml(&layout.asset_path());
    assert!(
        xml_select_value(
            &asset,
            "//ModOp[Asset/Values/Standard/GUID=\"110933\"]/Asset/Template"
        )
        .expect("select")
        .is_none()
    );

    // Create a custom session, then reset everything.
    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Reset Me".to_owned(),
        region: SessionRegion::Colony01,
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7".to_owned(),
        layout: Some("Cuba Libre".to_owned()),
    };
    let added = editor
        .add_session(&mut registry, MapPixel::new(700, 200), &selection)
        .expect("add");
    let guid = added.guid.clone();
    assert_eq!(
        editor.session_region(&guid).expect("region"),
        Some("Colony01".to_owned())
    );
    assert_eq!(editor.flag_icon(&guid), "flag_colony01.bmp");
    assert!(layout.session_mod_dir().join("data/config").exists());
    assert!(
        !layout.asset_path().exists() || read_xml(&layout.asset_path()).root_element().is_some()
    );

    // Restore a second editor from disk to confirm the session is persisted
    // in the asset/texts before reset.
    let close = editor.close(true).expect("close");
    assert!(close.saved);
    let mut reopened = WorldMapEditor::open(layout.clone(), base_names()).expect("reopen");
    assert_eq!(reopened.sessions().len(), 22);
    assert_eq!(
        reopened
            .sessions()
            .iter()
            .find(|row| row.guid == guid)
            .map(|row| row.display_name.as_str()),
        Some("Reset Me")
    );

    let ok_bytes = fs::read(layout.ok_path()).expect("ok");
    let report = reopened.reset_all_custom_sessions().expect("reset");
    assert_eq!(report.removed_custom_sessions, vec![guid.clone()]);
    assert!(report.restored_fc);
    assert_eq!(
        fs::read(layout.fc_path()).expect("fc"),
        ok_bytes,
        "BTRESET copies world_map_01.ok over world_map_01.fc"
    );
    for relative in ["data/config", "data/modgraphics", "data/sessions"] {
        assert!(
            !layout.session_mod_dir().join(relative).exists(),
            "{relative} must be removed by reset"
        );
        assert!(
            report
                .removed_paths
                .iter()
                .any(|path| path.ends_with(Path::new(relative)))
        );
    }
    assert!(!layout.asset_path().exists());
    assert_eq!(reopened.sessions().len(), 21);
    assert!(reopened.sessions().iter().all(|row| row.guid != guid));
    assert!(!reopened.changed);
    assert!(reopened.connections(true).is_empty());
    assert_eq!(reopened.session_region(&guid).expect("region"), None);
    let close = reopened.close(false).expect("close after reset");
    assert!(!close.restored);
    assert!(!layout.xml_path().exists());
    // The reset fc was already written from .ok; bytes still match.
    assert_eq!(fs::read(layout.fc_path()).expect("fc"), ok_bytes);
}

// ---------------------------------------------------------------------------
// Standalone CREATESESSION: Africa/Enbesa mapping and validation errors
// ---------------------------------------------------------------------------

#[test]
fn create_session_africa_uses_south_america_template_and_validates_request() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping Enbesa template test: bundled data not present");
        return;
    };
    let mut registry = GuidRegistry::new();
    let guid = registry
        .allocate_from(modtool_mods::Guid::new(SESSION_GUID_BASE), "test")
        .expect("guid")
        .to_string();
    let transfer_peers = vec![TransferPeer {
        guid: "180023".to_owned(),
        name: "Old World".to_owned(),
        x: "-0.795442".to_owned(),
        z: "-0.343082".to_owned(),
    }];
    let custom_sessions = vec![SessionPeer {
        guid: guid.clone(),
        name: "Enbesa Test".to_owned(),
    }];
    let request = CreateSessionRequest {
        session_guid: &guid,
        session_name: "Enbesa Test",
        region: SessionRegion::Africa,
        layout: Some("Aghuna"),
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7",
        world_x: 1.0,
        world_z: 2.0,
        transfer_peers: &transfer_peers,
        custom_sessions: &custom_sessions,
        replace_trelawney: false,
    };
    let report = create_session(&layout, &request, &mut registry).expect("create africa session");
    assert_eq!(report.clean_name, "enbesa_test");
    let asset = read_xml(&layout.asset_path());
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Template")
        ),
        "SessionSouthAmerica",
        "Enbesa must use the SouthAmerica session template (fix)"
    );
    let template_guid = registry
        .guids()
        .map(|guid| guid.to_string())
        .collect::<Vec<_>>();
    let template = template_guid
        .iter()
        .find(|candidate| **candidate != guid)
        .expect("template guid");
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template}\"]/Asset/Values/MapTemplate/TemplateRegion"
            )
        ),
        "Africa"
    );
    assert_eq!(
        select(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/Region")
        ),
        "114327"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/WorldMapAsset"
            )
        ),
        "data/graphics/ui/3d_objects/world_map/clickable_africa_01.cfg"
    );
    assert_eq!(
        select(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Values/Session/TransferData/Item[Session='180023']/Direction"
            )
        ),
        get_direction(1.0, -0.795_442, 2.0, -0.343_082)
    );
    // No traders checked => an empty FixedPreplacedParticipants element.
    assert_eq!(
        asset_modop_count(
            &asset,
            &format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template}\"]/Asset/Values/MapTemplate/FixedPreplacedParticipants/Item"
            )
        ),
        0
    );

    // Validation: missing layout / blank name / invalid GUID.
    let blank = CreateSessionRequest {
        session_name: "???",
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &blank, &mut registry),
        Err(WorldMapError::Invalid(_))
    ));
    let bad_layout = CreateSessionRequest {
        layout: Some("../Moderate"),
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &bad_layout, &mut registry),
        Err(WorldMapError::Invalid(_))
    ));
    let missing_layout = CreateSessionRequest {
        layout: Some("Does Not Exist"),
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &missing_layout, &mut registry),
        Err(WorldMapError::MissingFile(_))
    ));
    let base_guid = "180023";
    let not_custom = CreateSessionRequest {
        session_guid: base_guid,
        ..request.clone()
    };
    assert!(matches!(
        create_session(&layout, &not_custom, &mut registry),
        Err(WorldMapError::NotCustomSession(_))
    ));
}

// ---------------------------------------------------------------------------
// Discard / backup semantics (BTSAVECLOSE without save)
// ---------------------------------------------------------------------------

#[test]
fn discard_restores_fc_asset_texts_and_session_files() {
    let Some((_temp, layout)) = real_layout() else {
        eprintln!("skipping discard test: bundled data not present");
        return;
    };
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open");
    let fc_original = fs::read(layout.fc_path()).expect("fc");
    let asset_after_open = layout.asset_path().exists();
    let mut registry = GuidRegistry::new();
    let selection = NewSessionSelection {
        name: "Throw Away".to_owned(),
        region: SessionRegion::Moderate,
        traders: [false; 6],
        keyboard_shortcut: "Keypad 7".to_owned(),
        layout: Some("Caligula".to_owned()),
    };
    let added = editor
        .add_session(&mut registry, MapPixel::new(300, 500), &selection)
        .expect("add");
    let guid = added.guid.clone();
    let session_dir = layout
        .session_mod_dir()
        .join("data/sessions/maps/throw_away");
    assert!(session_dir.join("throw_away.a7t").is_file());
    assert!(layout.asset_path().is_file());
    assert!(layout.session_mod_dir().join("modtool.tag").is_file());
    let text_before = text(&layout.texts_path("german"));
    assert!(text_before.contains(&guid));

    // Discard: fc and asset (.last) are restored; with the port fix, created
    // session files and texts are rolled back as well.
    let close = editor.close(false).expect("discard");
    assert!(close.restored);
    assert!(close.xml_removed);
    assert_eq!(
        fs::read(layout.fc_path()).expect("fc after discard"),
        fc_original
    );
    assert_eq!(layout.asset_path().exists(), asset_after_open);
    assert!(
        !session_dir.join("throw_away.a7t").exists(),
        "files created by a discarded session must be removed"
    );
    assert!(
        !layout
            .session_mod_dir()
            .join("data/modgraphics/throw_away.png")
            .exists()
    );
    assert!(!layout.session_mod_dir().join("data/config").exists());
    assert!(!layout.texts_path("german").exists());
    assert!(!layout.xml_path().exists());

    // Now save a real session, reopen, delete it, and discard: the deleted
    // files must come back so the restored asset is not left dangling.
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open 2");
    let mut registry = GuidRegistry::new();
    let added = editor
        .add_session(&mut registry, MapPixel::new(300, 500), &selection)
        .expect("add 2");
    let guid = added.guid.clone();
    let session_dir = layout
        .session_mod_dir()
        .join("data/sessions/maps/throw_away");
    assert!(session_dir.join("throw_away.a7t").is_file());
    let close = editor.close(true).expect("save 2");
    assert!(close.saved);
    let fc_with_session = fs::read(layout.fc_path()).expect("fc with session");
    let mut editor = WorldMapEditor::open(layout.clone(), base_names()).expect("open 3");
    assert_eq!(editor.sessions().len(), 22);
    let deleted = editor.delete_session(&guid).expect("delete");
    assert!(!deleted.session.removed_files.is_empty());
    assert!(!session_dir.join("throw_away.a7t").exists());
    let close = editor.close(false).expect("discard delete");
    assert!(close.restored);
    assert_eq!(
        fs::read(layout.fc_path()).expect("fc restored"),
        fc_with_session
    );
    assert!(
        session_dir.join("throw_away.a7t").is_file(),
        "files deleted by a discarded delete must be restored"
    );
    assert!(
        layout
            .session_mod_dir()
            .join("data/modgraphics/throw_away.png")
            .is_file()
    );
    let asset = read_xml(&layout.asset_path());
    assert!(
        xml_select_value(
            &asset,
            &format!("//ModOp[Asset/Values/Standard/GUID=\"{guid}\"]/Asset/Template")
        )
        .expect("select")
        .is_some()
    );
    let german = read_xml(&layout.texts_path("german"));
    assert_eq!(
        select(&german, &format!("//ModOp/Text[GUID='{guid}']/Text")),
        "Throw Away"
    );
    // Reopening after the discard sees the session again.
    let mut reopened = WorldMapEditor::open(layout.clone(), base_names()).expect("open 4");
    assert_eq!(reopened.sessions().len(), 22);
    assert!(
        reopened
            .sessions()
            .iter()
            .any(|row| row.guid == guid && row.display_name == "Throw Away")
    );
    let _ = reopened.close(false);
}

// ---------------------------------------------------------------------------
// `ConnectionRow` public shape helper
// ---------------------------------------------------------------------------

#[test]
fn connection_row_is_publicly_constructible_for_gui_models() {
    let row = ConnectionRow {
        from_name: "A".to_owned(),
        from_guid: "1".to_owned(),
        to_name: "B".to_owned(),
        to_guid: "2".to_owned(),
        spline_name: "1_2".to_owned(),
        approximation_points: 2,
        missing_approximation: false,
    };
    assert_eq!(row.spline_name, "1_2");
}
