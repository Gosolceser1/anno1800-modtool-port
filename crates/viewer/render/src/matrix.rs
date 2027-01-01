//! Matrices of 4 by 4, column by column: the twins of those in app/gl_viewer.py.
pub type Matrix = [f64; 16];
pub type Point = [f64; 3];

pub const UNTURNED: Matrix =
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

const TINY: f64 = 1e-12;

/// First *second*, then *first*.
pub fn times(first: &Matrix, second: &Matrix) -> Matrix {
    std::array::from_fn(|at| (0..4).map(|k| first[k * 4 + at % 4] * second[at / 4 * 4 + k]).sum())
}

/// *point* with a 1 as its fourth number.
pub fn moved(matrix: &Matrix, [x, y, z]: Point) -> [f64; 4] {
    std::array::from_fn(|at| {
        matrix[at] * x + matrix[4 + at] * y + matrix[8 + at] * z + matrix[12 + at]
    })
}

pub fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn unit(own: Point) -> Point {
    let length = dot(own, own).sqrt() + TINY;
    own.map(|at| at / length)
}

pub fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// What an eye in the middle of the world sees that looks along *way*.
pub fn look_along(way: Point, up: Point) -> Matrix {
    let ahead = unit(way);
    let right = unit(cross(ahead, up));
    let over = cross(right, ahead);
    let mut found = [0.0; 16];
    for axis in 0..3 {
        found[4 * axis] = right[axis];
        found[4 * axis + 1] = over[axis];
        found[4 * axis + 2] = -ahead[axis];
    }
    found[15] = 1.0;
    found
}

/// A box without perspective: left and right, bottom and top, near and far.
pub fn parallel([left, right]: [f64; 2], [low, high]: [f64; 2], [near, far]: [f64; 2]) -> Matrix {
    let mut found = [0.0; 16];
    found[0] = 2.0 / (right - left);
    found[5] = 2.0 / (high - low);
    found[10] = -2.0 / (far - near);
    found[12] = -(right + left) / (right - left);
    found[13] = -(high + low) / (high - low);
    found[14] = -(far + near) / (far - near);
    found[15] = 1.0;
    found
}

/// The way back; None: there is none.
pub fn back(own: &Matrix) -> Option<Matrix> {
    // The determinant of what is left without a row and a column.
    let minor = |row: usize, column: usize| {
        let pick = |skip: usize| {
            let mut left = (0..4).filter(move |&at| at != skip);
            std::array::from_fn::<usize, 3, _>(|_| left.next().unwrap_or(0))
        };
        let (rows, columns) = (pick(row), pick(column));
        let at = |k: usize| -> Point { rows.map(|own_row| own[columns[k] * 4 + own_row]) };
        dot(at(0), cross(at(1), at(2)))
    };
    let sign = |a: usize, b: usize| if (a + b) % 2 == 0 { 1.0 } else { -1.0 };
    let whole: f64 = (0..4).map(|row| own[row] * sign(row, 0) * minor(row, 0)).sum();
    // Column c, row r of the way back leaves out row c and column r.
    (whole.abs() >= TINY)
        .then(|| std::array::from_fn(|at| sign(at / 4, at % 4) * minor(at / 4, at % 4) / whole))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back_is_nothing() {
        let mut own = look_along([0.3, -0.8, 0.5], [0.0, 1.0, 0.0]);
        own[12] = 7.0;
        own[3] = 0.1; // with perspective
        own[11] = -0.4;
        let both = times(&own, &back(&own).unwrap());
        for (at, value) in both.into_iter().enumerate() {
            let wanted = if at % 5 == 0 { 1.0 } else { 0.0 };
            assert!((value - wanted).abs() < 1e-12, "{at}: {value}");
        }
        assert_eq!(back(&[0.0; 16]), None);
    }
}
