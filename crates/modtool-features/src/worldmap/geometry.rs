//! From map coordinates to the window: CALCX, CALCZ, GETDISTANCE.

use super::*;

/// `CALCX($IN)` (source 77855–77857): world X → map-picture X.
///
/// `10 / 170 * (580 - input)`. The returned value is picture-relative; add
/// [`MAP_PICTURE_OFFSET_X`] for the window coordinate used by `WMDRAW`.
pub fn calc_x(input: f64) -> f64 {
    10.0 / 170.0 * (580.0 - input)
}

/// `RECALCX($IN)` (source 77858–77860): map-picture X → world X.
///
/// The original expression is `-(170 / 10 * $IN + -580)`.
pub fn recalc_x(input: f64) -> f64 {
    -(170.0 / 10.0 * input + -580.0)
}

/// `CALCZ($IN)` (source 77861–77863): world Z → map-picture Z.
pub fn calc_z(input: f64) -> f64 {
    10.0 / 170.0 * (input - 468.0)
}

/// `RECALCZ($IN)` (source 77864–77866): map-picture Z → world Z.
pub fn recalc_z(input: f64) -> f64 {
    170.0 / 10.0 * input + 468.0
}

/// `GETDISTANCE($X, $IX, $Y, $IY)` (source 77469–77473):
/// `Int(100 * sqrt((IX-X)^2 + (IY-Y)^2))`, truncated toward zero.
pub fn get_distance(x: f64, ix: f64, y: f64, iy: f64) -> i64 {
    let dx = (ix - x).abs();
    let dy = (iy - y).abs();
    (100.0 * (dx * dx + dy * dy).sqrt()).trunc() as i64
}

/// `GETDURATION($X, $IX, $Y, $IY)` (source 77474–77476):
/// `100 * GETDISTANCE(...)`.
///
/// This legacy approximation is kept; see the module gap note: it does not
/// match the hand-authored transfer durations of the base game.
pub fn get_duration(x: f64, ix: f64, y: f64, iy: f64) -> i64 {
    100 * get_distance(x, ix, y, iy)
}

/// `GETDIRECTION($FROMX, $TOX, $FROMY, $TOY)` (source 77477–77490).
///
/// `South`/`North` is chosen from the Z comparison (`FROMY < TOY` → South),
/// `West`/`East` from the X comparison (`FROMX < TOX` → West), concatenated in
/// that order. The unusual X convention is confirmed by retail `TransferData`
/// (see the module docs). Equal coordinates fall into `North`/`East`.
pub fn get_direction(from_x: f64, to_x: f64, from_y: f64, to_y: f64) -> &'static str {
    let north_south = if from_y < to_y { "South" } else { "North" };
    let east_west = if from_x < to_x { "West" } else { "East" };
    match (north_south, east_west) {
        ("South", "West") => "SouthWest",
        ("South", "East") => "SouthEast",
        ("North", "West") => "NorthWest",
        _ => "NorthEast",
    }
}

/// A route waypoint as held by `$WMLIST`: world X and world Z text.
///
/// The legacy list view stores the XML `x`/`z` strings when a spline is loaded
/// and `StringFormat("%.6f", CALCX/CALCZ)` when a point is added. Saving writes
/// these strings with the fixed [`SPLINE_Y`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePoint {
    /// World X text.
    pub x: String,
    /// World Z text.
    pub z: String,
}

impl RoutePoint {
    /// Build a point from text.
    pub fn new(x: impl Into<String>, z: impl Into<String>) -> Self {
        Self {
            x: x.into(),
            z: z.into(),
        }
    }

    /// Parse both coordinates.
    pub fn values(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, "route x")?;
        let z = parse_coordinate(&self.z, "route z")?;
        Ok((x, z))
    }
}

pub(super) fn parse_coordinate(raw: &str, context: &str) -> Result<f64, WorldMapError> {
    let value = raw.trim();
    let parsed = value
        .parse::<f64>()
        .map_err(|_| WorldMapError::InvalidCoordinate {
            context: context.to_owned(),
            value: raw.to_owned(),
        })?;
    if !parsed.is_finite() {
        return Err(WorldMapError::InvalidCoordinate {
            context: context.to_owned(),
            value: raw.to_owned(),
        });
    }
    Ok(parsed)
}

/// Validate a coordinate string and return it in a form safe for `splines.txt`
/// (`x;y;z` lines): trimmed, numeric, without separators/newlines.
pub(super) fn spline_coordinate_text(raw: &str, context: &str) -> Result<String, WorldMapError> {
    let value = raw.trim();
    parse_coordinate(value, context)?;
    if value
        .chars()
        .any(|c| c == ';' || c == '\r' || c == '\n' || c.is_control())
    {
        return Err(WorldMapError::InvalidCoordinate {
            context: context.to_owned(),
            value: raw.to_owned(),
        });
    }
    Ok(value.to_owned())
}

/// Picture-relative map coordinates (the mouse position minus the `(10, 50)`
/// picture offset in `WORLDMAPPER`, source 77056–77057).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPixel {
    /// Picture-relative X.
    pub x: i32,
    /// Picture-relative Z.
    pub z: i32,
}

impl MapPixel {
    /// Build picture-relative coordinates.
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// `true` when the point lies inside the strict `0 < x < 1024`,
    /// `0 < z < 800` test at source 77059 / 77342.
    pub const fn is_inside_picture(self) -> bool {
        self.x > 0 && self.x < MAP_PICTURE_WIDTH && self.z > 0 && self.z < MAP_PICTURE_HEIGHT
    }
}

/// Create a world-coordinate route point from picture-relative pixel
/// coordinates, matching the drag handler's `StringFormat("%.6f", CALCX/CALCZ)`
/// (source 77106–77113).
pub fn route_point_from_pixel(pixel: MapPixel) -> Result<RoutePoint, WorldMapError> {
    if !pixel.is_inside_picture() {
        return Err(WorldMapError::OutsideMap {
            x: pixel.x,
            z: pixel.z,
            width: MAP_PICTURE_WIDTH,
            height: MAP_PICTURE_HEIGHT,
        });
    }
    let x = calc_x(f64::from(pixel.x));
    let z = calc_z(f64::from(pixel.z));
    Ok(RoutePoint::new(format!("{x:.6}"), format!("{z:.6}")))
}
