//! Anno 117: the figures of a crowd, each drawn at many places.
//!
//! The twin of `places` in app/audience_117.py. The .bfg beside a .cfg holds, for each of its MODEL entries in their
//! order, every place where the figure is drawn (`EntityTransforms`, 48 bytes each: reader 0x1424bdde0 of the older
//! analysed exe).
use std::rc::Rc;

use crate::filedb::{self, Held};

const PLACE_BYTES: usize = 48;
/// A colour from here on, twice, is 1 or more (model_base.fxh ApplyModelEntityColor).
const NEUTRAL: u8 = 128;

/// Three rows of a matrix, the last (0, 0, 0, 1) left out. The posed mesh goes there first, then where its part stands.
pub type Row = [f32; 12];

#[derive(Default)]
pub struct Audience {
    /// For each MODEL its places; empty for one that is drawn once.
    pub places: Vec<Rc<Vec<Row>>>,
    /// How many places have a colour that would show; they are not read any further.
    pub tinted: usize,
}

fn row(raw: &[u8; PLACE_BYTES]) -> Row {
    let mut found = [0.0; 12];
    for (value, four) in found.iter_mut().zip(raw.as_chunks::<4>().0.iter()) {
        *value = f32::from_le_bytes(*four);
    }
    found
}

/// None: *data* is no such file.
pub fn read(data: &[u8]) -> Option<Audience> {
    let nodes = filedb::read(data)?;
    let models = filedb::child(&nodes, "Config").and_then(|config| filedb::child(config, "Models"));
    let mut found = Audience::default();
    for model in models.unwrap_or_default() {
        let own = |name| match &model.held {
            Held::Nodes(nodes) => filedb::bytes(nodes, name).unwrap_or_default(),
            Held::Bytes(_) => &[],
        };
        let rows = Some(own("EntityTransforms"))
            .filter(|raw| raw.len() % PLACE_BYTES == 0)
            .unwrap_or_default();
        found.places.push(Rc::new(rows.as_chunks::<PLACE_BYTES>().0.iter().map(row).collect()));
        let shows =
            |four: &&[u8; 4]| four[..3].iter().any(|&one| one < NEUTRAL) || four[3] < u8::MAX;
        found.tinted += own("EntityColors").as_chunks::<4>().0.iter().filter(shows).count();
    }
    Some(found)
}
