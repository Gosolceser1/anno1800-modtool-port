//! The floor that a building gives to those who walk on it: the MeshHeightmap of its .ifo.
//!
//! The twin of app/building_floor_117.py and _1800.py, which name the code of the games. It counts only inside the
//! rectangle around all the BuildBlockers.
use crate::cfg::Node;

pub(super) struct Floor {
    /// x and z of its first cell, and from one to the next.
    start: [f64; 2],
    step: [f64; 2],
    width: usize,
    /// Row by row along z.
    heights: Vec<f64>,
    low: [f64; 2],
    high: [f64; 2],
}

fn number(node: Option<&Node>, name: &str) -> f64 {
    node.and_then(|node| node.number(name)).unwrap_or(0.0)
}

impl Floor {
    /// *no_floor*: Anno 117, where a cell has its height in a tag of its own: that of a cell without one.
    pub fn read(text: &str, no_floor: Option<f64>) -> Option<Self> {
        let file = Node::read(text);
        let root = file.children.first()?;
        let grid = root.child("meshheightmap")?;
        let map = grid.child("heightmap");
        let cells = map.and_then(|map| map.child("map")).into_iter().flat_map(|map| &map.children);
        let height = |cell: &Node| match no_floor {
            Some(none) => cell.number("height").unwrap_or(none),
            None => cell.text.parse().unwrap_or(0.0),
        };
        let heights: Vec<f64> = cells.filter(|one| one.name == "i").map(height).collect();
        let blockers = root
            .children
            .iter()
            .filter(|one| one.name == "buildblocker")
            .flat_map(|one| &one.children);
        let points: Vec<[f64; 2]> = blockers
            .filter(|one| one.name == "position")
            .map(|one| ["xf", "zf"].map(|axis| number(Some(one), axis)))
            .collect();
        let edge = |axis: usize, of: fn(f64, f64) -> f64| {
            points.iter().map(|point| point[axis]).reduce(of)
        };
        let pair = |name: &str| ["x", "y"].map(|axis| number(grid.child(name), axis));
        let (width, step) = (number(map, "width") as usize, pair("stepsize"));
        // The game drops a grid of another size.
        let is_whole =
            !heights.is_empty() && heights.len() == width * number(map, "height") as usize;
        (is_whole && !step.contains(&0.0)).then_some(Self {
            start: pair("startpos"),
            step,
            width,
            heights,
            low: [edge(0, f64::min)?, edge(1, f64::min)?],
            high: [edge(0, f64::max)?, edge(1, f64::max)?],
        })
    }

    /// Its height above the building's own; None outside of it.
    pub fn height(&self, x: f64, z: f64) -> Option<f64> {
        let place = [x, z];
        if (0..2).any(|axis| place[axis] < self.low[axis] || place[axis] > self.high[axis]) {
            return None;
        }
        let [across, along]: [f64; 2] =
            std::array::from_fn(|axis| (place[axis] - self.start[axis]) / self.step[axis]);
        let (column, row) = (across.floor(), along.floor());
        let (right, down) = (across - column, along - row);
        let (column, row) = (column as i64, row as i64);
        let line =
            |row| (1.0 - right) * self.cell(column, row) + right * self.cell(column + 1, row);
        Some((1.0 - down) * line(row) + down * line(row + 1))
    }

    /// Beyond its edge the last cell counts on.
    fn cell(&self, column: i64, row: i64) -> f64 {
        let last = (self.heights.len() / self.width) as i64 - 1;
        let (row, column) =
            (row.clamp(0, last) as usize, column.clamp(0, self.width as i64 - 1) as usize);
        self.heights[row * self.width + column]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_floor_is_even_between_its_cells() {
        let text = "<Info><BuildBlocker><Position><xf>-1</xf><zf>-1</zf></Position><Position><xf>1</xf><zf>1</zf>
            </Position></BuildBlocker><MeshHeightmap><StartPos><x>-1</x><y>-1</y></StartPos><StepSize><x>2</x><y>2</y>
            </StepSize><Heightmap><Width>2</Width><Height>2</Height><Map><i>0</i><i>2</i><i>0</i><i>2</i></Map>
            </Heightmap></MeshHeightmap></Info>";
        let floor = Floor::read(text, None).unwrap();
        let heights = [[0.0, 0.5], [1.0, 1.0], [1.5, 0.0]].map(|[x, z]| floor.height(x, z));
        assert_eq!(heights, [Some(1.0), Some(2.0), None]);
    }
}
