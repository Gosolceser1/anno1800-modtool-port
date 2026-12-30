//! The map as a picture (WMDRAW).

use super::*;

/// Signed AutoIt value of `$WMPEN = _GDIPLUS_PENCREATE(-2130706433, 2)`
/// (source 76742).
pub const WMDRAW_LINE_PEN_SIGNED: i32 = -2_130_706_433;
/// `$WMPEN` ARGB: `0x80FFFFFF` (50% white, alpha 128), width 2.
pub const WMDRAW_LINE_PEN_ARGB: u32 = WMDRAW_LINE_PEN_SIGNED as u32;
/// Signed AutoIt value of `$WMPEN2 = _GDIPLUS_PENCREATE(-8323200, 2)`
/// (source 76743).
pub const WMDRAW_SELECT_PEN_SIGNED: i32 = -8_323_200;
/// `$WMPEN2` ARGB: `0xFF80FF80` (opaque light green, RGB 128/255/128),
/// width 2.
pub const WMDRAW_SELECT_PEN_ARGB: u32 = WMDRAW_SELECT_PEN_SIGNED as u32;
/// Pen width passed to both `_GDIPLUS_PENCREATE` calls (source 76742/76743).
pub const WMDRAW_PEN_WIDTH: u32 = 2;
/// Selected-node ellipse bounding box (`DrawEllipse(SX-2, SY-2, 4, 4)`,
/// source 76765): 4×4 (radius 2 around the selected point).
pub const WMDRAW_MARKER_DIAMETER: f64 = 4.0;

/// Picture pixels of the route rows (`$WMLIST`: world X, world Z) for
/// [`draw_worldmap_routes`]. The original draws on the window and therefore
/// adds the position of the picture (`+ 10`, `+ 50`).
pub fn worldmap_route_points(rows: &[RoutePoint]) -> Result<Vec<(i32, i32)>, WorldMapError> {
    rows.iter()
        .map(|row| {
            let (x, z) = row.values()?;
            Ok((round_map_pixel(recalc_x(x)), round_map_pixel(recalc_z(z))))
        })
        .collect()
}

fn round_map_pixel(value: f64) -> i32 {
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// `WMDRAW` (source 76740–76770) pixel renderer: draws the width-2 route
/// polyline between consecutive `points` with [`WMDRAW_LINE_PEN_ARGB`]
/// (`0x80FFFFFF`, SourceOver-blended over the existing RGBA8 pixels) and,
/// when `selected` indexes a point, the width-2 selected-node ellipse at
/// `(sx - 2, sy - 2)` size 4×4 with [`WMDRAW_SELECT_PEN_ARGB`]
/// (`0xFF80FF80`).
///
/// `pixels` is top-down RGBA8 (`width * height * 4` bytes; pixels past a
/// shorter buffer are skipped). All geometry is clipped to the image bounds;
/// out-of-range points and selections are ignored without panicking.
/// Zero-length segments draw nothing. Lines use flat caps and linear
/// anti-aliased coverage; the opaque selected ring is centred on the radius-2
/// outline (pen width 2), so its anti-aliased footprint extends up to 1.5 px
/// from the ellipse, matching GDI+'s centered pen stroke.
///
/// `$ERASE <> 0` (reset the picture to `res\WorldMap.jpg` and show flags,
/// 76744–76750) is implemented in `modtool-gui::worldmap_app`: it decodes the
/// map with `icon_ui::decode_image(res/WorldMap.jpg)`, calls this function on
/// its RGBA buffer, and uploads it via `NativeForm::set_image_rgba("$WMPIC",
/// ...)`.
pub fn draw_worldmap_routes(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    points: &[(i32, i32)],
    selected: Option<usize>,
) {
    let Some(canvas) = PixelCanvas::new(pixels, width, height) else {
        return;
    };
    for pair in points.windows(2) {
        draw_route_line(pixels, canvas, pair[0], pair[1], WMDRAW_LINE_PEN_ARGB);
    }
    if let Some(&(sx, sy)) = selected.and_then(|index| points.get(index)) {
        draw_selection_ring(pixels, canvas, sx, sy, WMDRAW_SELECT_PEN_ARGB);
    }
}

#[derive(Debug, Clone, Copy)]
struct PixelCanvas {
    width: usize,
    stride: usize,
    pub(super) rows: usize,
}

impl PixelCanvas {
    fn new(pixels: &[u8], width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let width = width as usize;
        let height = height as usize;
        let stride = width.checked_mul(4)?;
        let rows = height.min(pixels.len() / stride);
        if rows == 0 {
            return None;
        }
        Some(Self {
            width,
            stride,
            rows,
        })
    }

    fn blend(self, pixels: &mut [u8], x: usize, y: usize, argb: u32, coverage: f64) {
        let offset = y * self.stride + x * 4;
        let Some(dst) = pixels.get_mut(offset..offset + 4) else {
            return;
        };
        source_over(dst, argb, coverage);
    }
}

/// Pixel-index range whose half-integer centers (`index + 0.5`) can fall in
/// the geometric interval `[min_coord, max_coord]`, clamped to `0..limit`.
fn pixel_index_range(min_coord: f64, max_coord: f64, limit: usize) -> Option<(usize, usize)> {
    if limit == 0 || !min_coord.is_finite() || !max_coord.is_finite() {
        return None;
    }
    let last = (limit - 1) as f64;
    let low = (min_coord - 0.5).floor().max(0.0);
    let high = (max_coord - 0.5).ceil().min(last);
    if high < low {
        return None;
    }
    Some((low as usize, high as usize))
}

/// Anti-aliased width-2 line with flat caps (`_GDIPLUS_GRAPHICSDRAWLINE`
/// 76758): `coverage` is the product of the perpendicular half-width edge
/// (`half_width + 0.5 - distance`) and the along-segment flat-cap edge.
fn draw_route_line(
    pixels: &mut [u8],
    canvas: PixelCanvas,
    from: (i32, i32),
    to: (i32, i32),
    argb: u32,
) {
    let x0 = f64::from(from.0);
    let y0 = f64::from(from.1);
    let x1 = f64::from(to.0);
    let y1 = f64::from(to.1);
    let dx = x1 - x0;
    let dy = y1 - y0;
    let length = dx.hypot(dy);
    if length <= f64::EPSILON {
        return;
    }
    let half_width = f64::from(WMDRAW_PEN_WIDTH) * 0.5;
    let edge = half_width + 0.5;
    let Some((px_start, px_end)) =
        pixel_index_range(x0.min(x1) - edge, x0.max(x1) + edge, canvas.width)
    else {
        return;
    };
    let Some((py_start, py_end)) =
        pixel_index_range(y0.min(y1) - edge, y0.max(y1) + edge, canvas.rows)
    else {
        return;
    };
    let tx = dx / length;
    let ty = dy / length;
    for py in py_start..=py_end {
        let cy = py as f64 + 0.5;
        for px in px_start..=px_end {
            let cx = px as f64 + 0.5;
            let rx = cx - x0;
            let ry = cy - y0;
            let along = rx * tx + ry * ty;
            let along_coverage = (along + 0.5).min(length - along + 0.5).clamp(0.0, 1.0);
            if along_coverage <= 0.0 {
                continue;
            }
            let perpendicular = (rx * ty - ry * tx).abs();
            let perpendicular_coverage = (edge - perpendicular).clamp(0.0, 1.0);
            let coverage = along_coverage.min(perpendicular_coverage);
            if coverage > 0.0 {
                canvas.blend(pixels, px, py, argb, coverage);
            }
        }
    }
}

/// Anti-aliased width-2 circle outline for the selected-node marker
/// (`DrawEllipse(SX - 2, SY - 2, 4, 4)`, 76765): the 4×4 ellipse is a
/// radius-2 circle centered on `(sx, sy)`; the stroke distance is
/// `|distance - radius|` and the pen half-width is 1.
fn draw_selection_ring(pixels: &mut [u8], canvas: PixelCanvas, sx: i32, sy: i32, argb: u32) {
    let cx = f64::from(sx);
    let cy = f64::from(sy);
    let radius = WMDRAW_MARKER_DIAMETER * 0.5;
    let edge = f64::from(WMDRAW_PEN_WIDTH) * 0.5 + 0.5;
    let extent = radius + edge;
    let Some((px_start, px_end)) = pixel_index_range(cx - extent, cx + extent, canvas.width) else {
        return;
    };
    let Some((py_start, py_end)) = pixel_index_range(cy - extent, cy + extent, canvas.rows) else {
        return;
    };
    for py in py_start..=py_end {
        let py_center = py as f64 + 0.5;
        for px in px_start..=px_end {
            let px_center = px as f64 + 0.5;
            let distance = (px_center - cx).hypot(py_center - cy);
            let stroke_distance = (distance - radius).abs();
            let coverage = (edge - stroke_distance).clamp(0.0, 1.0);
            if coverage > 0.0 {
                canvas.blend(pixels, px, py, argb, coverage);
            }
        }
    }
}

/// Straight-alpha SourceOver of `argb` with effective alpha
/// `pen_alpha * coverage` over one RGBA8 pixel.
fn source_over(dst: &mut [u8], argb: u32, coverage: f64) {
    let coverage = coverage.clamp(0.0, 1.0);
    if coverage <= 0.0 {
        return;
    }
    let src_a = f64::from((argb >> 24) & 0xFF) / 255.0 * coverage;
    if src_a <= 0.0 {
        return;
    }
    let src = [
        f64::from((argb >> 16) & 0xFF),
        f64::from((argb >> 8) & 0xFF),
        f64::from(argb & 0xFF),
    ];
    let dst_a = f64::from(dst[3]) / 255.0;
    let inv = 1.0 - src_a;
    let out_a = src_a + dst_a * inv;
    if out_a <= 0.0 {
        dst.fill(0);
        return;
    }
    for channel in 0..3 {
        let value = (src[channel] * src_a + f64::from(dst[channel]) * dst_a * inv) / out_a;
        dst[channel] = value.round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Reduce a waypoint list once (the fixed "Reduce waypoints" operation).
///
/// The original loop deleted indexes while iterating with a shifting list. The
/// port keeps the first and last waypoint and every second interior point, so
/// endpoints are never lost and the list is roughly halved. Lists of two or
/// fewer points are returned unchanged.
pub fn halve_route(points: &[RoutePoint]) -> Vec<RoutePoint> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() / 2 + 2);
    out.push(points[0].clone());
    let mut index = 2usize;
    while index + 1 < points.len() {
        out.push(points[index].clone());
        index += 2;
    }
    if out.last() != points.last()
        && let Some(last) = points.last()
    {
        out.push(last.clone());
    }
    out
}

/// Apply [`halve_route`] repeatedly until the route has at most `max_points`.
///
/// The legacy load path reduced a route while it had more than 64 points
/// (`$G_REDUCE_SPLINES`, source 77152–77162). `max_points` below 2 is clamped
/// to 2.
pub fn reduce_route_to_max(points: &[RoutePoint], max_points: usize) -> Vec<RoutePoint> {
    let limit = max_points.max(2);
    let mut current = points.to_vec();
    while current.len() > limit {
        let next = halve_route(&current);
        if next.len() >= current.len() {
            break;
        }
        current = next;
    }
    current
}
