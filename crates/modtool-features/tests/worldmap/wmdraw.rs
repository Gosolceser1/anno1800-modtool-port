use super::*;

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
        vec![(580, 468), (378, 670), (782, 266)],
        "RECALCX/RECALCZ on the picture, rounded to the nearest pixel"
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
