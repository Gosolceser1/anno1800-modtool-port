//! The camera that the game looks at a portrait with: a `.portraitcam` file (also
//! `.portraitcamleft` and `.portraitcamright`).
//!
//! It is one of the game's binary tag files. The names of its tags stand in a table at its end and
//! are read from there (`anno_files::filedb`), so nothing here knows their numbers. A file says the
//! camera's angle `FoV` in radians, where it stands (`From`), what it looks at (`At`), which way is
//! up (`Up`) and the `Direction` from the one to the other, all in the space of the game.
use anno_files::filedb::{self, Entry, Held};

/// A camera of the game, in the game's own space (x is not mirrored yet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortraitCam {
    /// The whole angle from the left of the picture to its right, in radians. That it is this
    /// angle and not the one from bottom to top was found by comparing pictures with screenshots
    /// of the game; the file does not say.
    pub fov: f64,
    pub from: [f64; 3],
    pub at: [f64; 3],
    pub up: [f64; 3],
    /// From `from` towards `at`, of length 1.
    pub direction: [f64; 3],
}

/// The bytes of the first attribute with that *name*, at any depth.
fn found<'a>(nodes: &[Entry<'a>], name: &str) -> Option<&'a [u8]> {
    nodes.iter().find_map(|one| match &one.held {
        Held::Bytes(own) if one.name.eq_ignore_ascii_case(name) => Some(*own),
        Held::Bytes(_) => None,
        Held::Nodes(inside) => found(inside, name),
    })
}

fn float(bytes: &[u8]) -> Option<f64> {
    Some(f64::from(f32::from_le_bytes(bytes.try_into().ok()?))).filter(|own| own.is_finite())
}

impl PortraitCam {
    /// Read the bytes of a camera file. An error names what is missing or broken.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let nodes = filedb::read(bytes).ok_or("it is no tag file of the game")?;
        let one = |name: &str| {
            let own = found(&nodes, name).ok_or(format!("it has no {name}"))?;
            float(own).ok_or(format!("its {name} is no number"))
        };
        let three = |name: &str| {
            let own = found(&nodes, name).ok_or(format!("it has no {name}"))?;
            let parts = own.as_chunks::<4>().0;
            match parts {
                [x, y, z] => [float(x), float(y), float(z)]
                    .into_iter()
                    .collect::<Option<Vec<f64>>>()
                    .and_then(|own| own.try_into().ok())
                    .ok_or(format!("its {name} has a part that is no number")),
                _ => Err(format!("its {name} has {} bytes, not 12", own.len())),
            }
        };
        let own: Self = Self {
            fov: one("FoV")?,
            from: three("From")?,
            at: three("At")?,
            up: three("Up")?,
            direction: three("Direction")?,
        };
        if !(own.fov > 0.0 && own.fov < std::f64::consts::PI) {
            return Err(format!("its FoV of {} is no angle of a camera", own.fov));
        }
        if own.from == own.at {
            return Err("it looks at the place where it stands".into());
        }
        Ok(own)
    }

    /// How far it stands from what it looks at.
    pub fn distance(&self) -> f64 {
        let way: [f64; 3] = std::array::from_fn(|axis| self.at[axis] - self.from[axis]);
        way.iter().map(|own| own * own).sum::<f64>().sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in the layout without a mark: numbers of 16 bits, lengths of one byte.
    fn small() -> Vec<u8> {
        let mut own = vec![1, 0x80, 4];
        own.extend(0.25_f32.to_le_bytes());
        own.extend([2, 0]);
        for (number, three) in [
            (2_u8, [1.0_f32, 2.0, -20.0]),
            (3, [1.0, 2.0, -19.0]),
            (4, [0.0, 1.0, 0.0]),
            (5, [0.0, 0.0, 1.0]),
        ] {
            own.extend([number, 0x80, 12]);
            three.iter().for_each(|part| own.extend(part.to_le_bytes()));
        }
        own.extend([0, 0, 0, 0]);
        let names = own.len() as u32;
        own.push(1);
        own.extend(b"ViewDescription\0");
        own.extend([2, 0]);
        own.push(5);
        for (name, number) in [("FoV", 1_u8), ("From", 2), ("At", 3), ("Up", 4), ("Direction", 5)] {
            own.extend(name.as_bytes());
            own.extend([0, number, 0x80]);
        }
        own.extend(names.to_le_bytes());
        own
    }

    #[test]
    fn a_camera_is_read_by_the_names_of_its_tags() {
        let own = PortraitCam::read(&small()).unwrap();
        assert_eq!(own.fov, 0.25);
        assert_eq!((own.from, own.at), ([1.0, 2.0, -20.0], [1.0, 2.0, -19.0]));
        assert_eq!((own.up, own.direction), ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]));
        assert_eq!(own.distance(), 1.0);
    }

    #[test]
    fn what_is_no_camera_is_told() {
        assert!(PortraitCam::read(&[]).is_err());
        let mut cut = small();
        cut[0] = 9; // the angle has a number that the table does not name
        assert_eq!(PortraitCam::read(&cut).unwrap_err(), "it has no FoV");
    }
}
