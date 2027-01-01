//! One shipped grid: the tag ProbeGrid of a .bfg.
use super::ProbeRules;
use super::sum::byte;
use crate::filedb::{Entry, Held, bytes, child, read};

pub(super) const PARTS: [&str; 4] =
    ["Occlusion", "IrradianceRed", "IrradianceGreen", "IrradianceBlue"];
/// Numbers of one cell.
pub(super) const CELL: usize = 4 * PARTS.len();

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// Cells along x, y and z.
    pub size: [usize; 3],
    /// Its lowest corner, in the object.
    pub origin: [f64; 3],
    /// The width of a cell.
    pub cell: f64,
    /// `CELL` numbers a cell; x runs fastest, then y, then z.
    pub values: Vec<f32>,
}

fn numbers<const N: usize>(data: Option<&[u8]>) -> Option<[[u8; 4]; N]> {
    data?.as_chunks::<4>().0.try_into().ok()
}

impl Grid {
    /// None: there is none, or an empty one.
    pub fn read(data: &[u8]) -> Result<Option<Self>, String> {
        let nodes = read(data).ok_or("no FileDB")?;
        let Some(own) = child(&nodes, "Config").and_then(|own| child(own, "ProbeGrid")) else {
            return Ok(None);
        };
        let size = numbers::<3>(bytes(own, "Dimensions")).map(|own| own.map(i32::from_le_bytes));
        let origin = numbers::<3>(bytes(own, "GridOriginRS"))
            .map(|own| own.map(|own| f32::from_le_bytes(own).into()));
        let cell =
            numbers::<1>(bytes(own, "VoxelSizeRS")).map(|own| f32::from_le_bytes(own[0]).into());
        let (Some(size), Some(origin), Some(cell), Some(cells)) =
            (size, origin, cell, child(own, "Data"))
        else {
            return Ok(None);
        };
        if size.iter().any(|&own| own <= 0) {
            return Ok(None);
        }
        let size = size.map(|own| own as usize);
        if cells.len() != size.iter().product::<usize>() {
            return Err(format!("a grid of {size:?} with {} cells", cells.len()));
        }
        let mut values = vec![0.0; CELL * cells.len()];
        for (cell, to) in cells.iter().zip(values.as_chunks_mut::<CELL>().0.iter_mut()) {
            let Entry { held: Held::Nodes(own), .. } = cell else { continue };
            for (name, to) in PARTS.iter().zip(to.as_chunks_mut::<4>().0.iter_mut()) {
                if let Some(own) = numbers::<4>(bytes(own, name)) {
                    to.copy_from_slice(&own.map(f32::from_le_bytes));
                }
            }
        }
        Ok(Some(Self { size, origin, cell, values }))
    }

    /// After a stay in signed bytes.
    pub(super) fn rounded(mut self, rules: &ProbeRules) -> Self {
        let scales = rules.ranges.map(|own| own / rules.steps);
        for (at, own) in self.values.iter_mut().enumerate() {
            let scale = scales[at % scales.len()];
            *own = (f64::from(byte(f64::from(*own) / scale)) * scale) as f32;
        }
        self
    }
}
