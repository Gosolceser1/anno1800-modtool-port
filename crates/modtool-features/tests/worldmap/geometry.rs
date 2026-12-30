use super::*;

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
fn waypoint_reduction_keeps_both_ends() {
    // Reduction: endpoints are always preserved and the count shrinks.
    let points: Vec<RoutePoint> = (0..169)
        .map(|index| RoutePoint::new(format!("{}.000000", index), "0.000000"))
        .collect();
    let mut five = points[..5].to_vec();
    thin_route(&mut five);
    let kept: Vec<&str> = five.iter().map(|point| point.x.as_str()).collect();
    assert_eq!(kept, ["0.000000", "1.000000", "3.000000", "4.000000"]);
    let mut two = points[..2].to_vec();
    thin_route(&mut two);
    assert_eq!(two, points[..2]);
    let mut route = points[..121].to_vec();
    while route.len() > 64 {
        thin_route(&mut route);
    }
    assert_eq!(route.len(), 55);
    assert_eq!(route[0], points[0]);
    assert_eq!(route[54], points[120]);
}
