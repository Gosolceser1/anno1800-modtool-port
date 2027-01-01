//! What a .cfg names and its game does not ship: in one line for the log, and for the report about the object.
use std::collections::BTreeSet;

use crate::game::PICTURES;
use crate::material::{Alpha, Material};
use crate::rdm::Mesh;

/// What of them is not drawn because of that.
pub fn unseen(many: usize) -> Option<String> {
    match many {
        0 => None,
        1 => Some("A material has no colour without it: its parts are not drawn".into()),
        _ => {
            Some(format!("{many} materials have no colour without them: their parts are not drawn"))
        }
    }
}

/// Zeros in place of the colour: of its alpha too.
pub fn is_unseen(own: &Material) -> bool {
    own.zeros.diffuse && !own.missing.is_empty()
}

/// How many parts are drawn, as far as the game ships their pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub whole: usize,
    pub in_part: usize,
    pub not: usize,
}

impl Drawn {
    pub fn lacks(materials: &[Material]) -> bool {
        materials.iter().any(is_unseen)
    }

    /// One more part. *meshes*: only what they use of the materials counts; None: all of them do, as with a decal.
    pub fn adds(&mut self, materials: &[Material], meshes: Option<&[Mesh]>) {
        let used = meshes.map(|all| {
            let groups = all.iter().flat_map(|own| &own.groups).filter(|own| own.count > 0);
            groups.map(|own| own.material as usize).collect::<BTreeSet<_>>()
        });
        let is_used = |at: usize| used.as_ref().is_none_or(|own| own.contains(&at));
        let mine = materials.iter().enumerate().filter(|own| is_used(own.0)).map(|own| own.1);
        // What only cuts a hole is no surface.
        let mine: Vec<_> = mine.filter(|own| own.alpha != Alpha::Cut).collect();
        match mine.iter().filter(|own| is_unseen(own)).count() {
            0 => self.whole += 1,
            lost if lost == mine.len() => self.not += 1,
            _ => self.in_part += 1,
        }
    }

    /// None: all are drawn whole.
    pub fn told(&self) -> Option<String> {
        let own = [(self.in_part, "only in part"), (self.not, "not at all")];
        let own = own.iter().filter(|own| own.0 > 0);
        let own: Vec<_> = own.map(|(many, how)| format!("{many} {how}")).collect();
        (!own.is_empty()).then(|| format!("{}: pictures not shipped", own.join(", ")))
    }
}

/// None: all textures of these materials are there. *name*: the file of the object.
pub fn told<'a>(name: &str, all: impl Iterator<Item = &'a Material>) -> Option<String> {
    let (mut lost, mut unseen) = (BTreeSet::new(), 0);
    for own in all {
        lost.extend(own.missing.iter().filter_map(|own| picture(own)));
        unseen += usize::from(is_unseen(own));
    }
    let (first, many) = (lost.first()?, lost.len());
    let name = name.rsplit('/').next().unwrap_or(name);
    let lacks = match many {
        1 => format!("{name} names a texture that the game does not ship: {first}"),
        _ => format!(
            "{name} names {many} textures that the game does not ship, the first is {first}"
        ),
    };
    Some(match self::unseen(unseen) {
        None => lacks,
        Some(own) => format!("{lacks}. {own}"),
    })
}

/// The file that `Material::missing` names there. None: it says what else the material lacks.
pub fn picture(own: &str) -> Option<String> {
    let own = own.replace('\\', "/").to_lowercase();
    let is_file =
        own.contains('/') && own.rsplit_once('.').is_some_and(|(_, end)| PICTURES.contains(&end));
    is_file.then_some(own)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zeros::Zeros;

    #[test]
    fn a_part_without_a_surface_is_not_drawn_whole() {
        let lost = Material {
            missing: vec!["data/a/b_diff.tga".into()],
            zeros: Zeros { diffuse: true, ..Zeros::default() },
            ..Material::default()
        };
        let hole = Material { alpha: Alpha::Cut, ..Material::default() };
        let all = [Material::default(), lost, hole];
        let uses = |own: &[u32]| {
            let group = |&material| crate::rdm::Group { material, first: 0, count: 3 };
            vec![Mesh { groups: own.iter().map(group).collect(), ..Mesh::default() }]
        };
        let mut drawn = Drawn::default();
        for own in [uses(&[0]), uses(&[0, 1]), uses(&[1]), uses(&[1, 2])] {
            drawn.adds(&all, Some(&own));
        }
        assert_eq!(drawn, Drawn { whole: 1, in_part: 1, not: 2 });
        assert_eq!(drawn.told().unwrap(), "1 only in part, 2 not at all: pictures not shipped");
        drawn.adds(&all[1..2], None);
        assert_eq!(drawn.not, 3);
        assert_eq!(Drawn { whole: 4, ..Drawn::default() }.told(), None);
    }

    #[test]
    fn each_texture_counts_once() {
        let lacks = |missing: &[&str], diffuse| Material {
            missing: missing.iter().map(|own| own.to_string()).collect(),
            zeros: Zeros { diffuse, ..Zeros::default() },
            ..Material::default()
        };
        let of = |all: &[Material]| told("data/a/forum_01.cfg", all.iter());
        assert_eq!(of(&[lacks(&[], true), lacks(&["the sheen"], false)]), None);
        assert_eq!(
            of(&[lacks(&["data/a/b_metal.tga"], false), lacks(&["data\\A\\b_metal.tga"], false)])
                .unwrap(),
            "forum_01.cfg names a texture that the game does not ship: data/a/b_metal.tga"
        );
        assert_eq!(
            of(&[lacks(&["data/a/b.tga", "data/a/c.psd"], true), lacks(&["data/a/b.tga"], true)])
                .unwrap(),
            "forum_01.cfg names 2 textures that the game does not ship, the first is data/a/b.tga. \
             2 materials have no colour without them: their parts are not drawn"
        );
    }
}
