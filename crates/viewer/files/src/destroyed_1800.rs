//! What Anno 1800 lets go off at an object that is destroyed, as its data says it. The rules: 0x142069260 reads
//! `Attackable` (`ExplosionEffects`, `ExplosionEffectsMin` and `Max`), 0x140cf4440 starts them at the dummies "expl";
//! 0x140cf1bb0 starts `TurretExplosionEffectAsset` of `Attacker` at the dummy "warflag".
use std::collections::HashMap;

use crate::cfg::{Node, resolved};
use crate::game::Game;

pub const PLACES: &str = "expl";
pub const TURRET: &str = "warflag";

/// Of one object. The game rolls how many there are, from the first number of *count* to the second, and which file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Destroyed {
    pub files: Vec<String>,
    pub count: [usize; 2],
    /// It goes off only where the object has the dummy `TURRET`.
    pub turret: Option<String>,
}

/// What an asset, a template or the defaults say; empty and None: nothing.
#[derive(Clone, Debug, Default)]
pub struct Said {
    files: Vec<String>,
    /// It has an entry without a file: that is the one of the defaults.
    is_usual: bool,
    least: Option<usize>,
    most: Option<usize>,
    turret: Option<i64>,
}

impl Said {
    /// *values*: what holds `Attackable` and `Attacker`.
    pub fn of(values: Option<&Node>) -> Self {
        let Some(values) = values else { return Self::default() };
        let (hurt, guns) = (values.child("attackable"), values.child("attacker"));
        let number = |name: &str| hurt?.child(name)?.text.trim().parse().ok();
        let effects = hurt.and_then(|own| own.child("explosioneffects"));
        let items =
            || effects.iter().flat_map(|own| &own.children).filter(|own| own.name == "item");
        let file =
            |own: &Node| own.child("explosioneffectfilepath").map(|own| resolved("", &own.text));
        Self {
            files: items().filter_map(file).collect(),
            is_usual: items().any(|own| file(own).is_none()),
            least: number("explosioneffectsmin"),
            most: number("explosioneffectsmax"),
            turret: guns
                .and_then(|own| own.child("turretexplosioneffectasset")?.text.trim().parse().ok()),
        }
    }

    /// Take from *other* what this does not say itself.
    pub fn fills(&mut self, other: &Self) {
        if self.files.is_empty() && !self.is_usual {
            (self.files, self.is_usual) = (other.files.clone(), other.is_usual);
        }
        self.least = self.least.or(other.least);
        self.most = self.most.or(other.most);
        self.turret = self.turret.or(other.turret);
    }

    /// *usual*: the file of the defaults; *turrets*: the file of an asset. None: nothing goes off.
    pub fn done(
        &self,
        usual: Option<&str>,
        turrets: impl Fn(i64) -> Option<String>,
        game: &Game,
    ) -> Option<Destroyed> {
        let is_there = |own: &String| game.has(own);
        let usual = usual.filter(|_| self.is_usual).map(str::to_owned);
        let files: Vec<String> = self.files.iter().cloned().chain(usual).filter(is_there).collect();
        let count = [self.least, self.most].map(|own| own.unwrap_or(0));
        let turret = self.turret.and_then(turrets).filter(is_there);
        let has_any = !files.is_empty() && count[1] > 0;
        (has_any || turret.is_some()).then(|| Destroyed {
            files: if has_any { files } else { Vec::new() },
            count,
            turret,
        })
    }
}

/// What the templates say, by their names.
pub fn of_templates(node: &Node, found: &mut HashMap<String, Said>) {
    for one in &node.children {
        if one.name == "template" {
            found.insert(one.value("name").into(), Said::of(one.child("properties")));
        } else {
            of_templates(one, found);
        }
    }
}

/// The file of an entry without one: `DefaultContainerValues` in the properties.
pub fn usual(properties: &Node) -> Option<String> {
    let own = properties.children.iter().find_map(|own| match own.name.as_str() {
        "defaultcontainervalues" => {
            let own = own.child("attackable")?.child("explosioneffects")?;
            Some(resolved("", &own.child("explosioneffectfilepath")?.text))
        }
        _ => None,
    });
    own.or_else(|| properties.children.iter().find_map(usual))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_asset_leaves_out_its_template_says() {
        let read = |text: &str| Said::of(Some(&Node::read(text)));
        let own = "<Values><Attackable><ExplosionEffects><Item><ExplosionEffectFilePath>data/a.cfg</ExplosionEffectFilePath></Item></ExplosionEffects><ExplosionEffectsMax>3</ExplosionEffectsMax></Attackable></Values>";
        let template = "<Values><Attackable><ExplosionEffects><Item/></ExplosionEffects><ExplosionEffectsMin>1</ExplosionEffectsMin><ExplosionEffectsMax>1</ExplosionEffectsMax></Attackable><Attacker><TurretExplosionEffectAsset>7</TurretExplosionEffectAsset></Attacker></Values>";
        let unwrapped =
            |text: &str| Node::read(text).find("values").cloned().map(|own| Said::of(Some(&own)));
        let (mut own, from) = (
            unwrapped(own).unwrap_or_else(|| read(own)),
            unwrapped(template).unwrap_or_else(|| read(template)),
        );
        own.fills(&from);
        assert_eq!((own.files.as_slice(), own.is_usual), (&["data/a.cfg".to_owned()][..], false));
        assert_eq!((own.least, own.most, own.turret), (Some(1), Some(3), Some(7)));
    }

    /// Reads the installed game.
    #[test]
    #[ignore]
    fn the_buildings_of_the_harbour_have_their_own() {
        let game = Game::open(std::path::Path::new(
            "C:/Program Files (x86)/Steam/steamapps/common/Anno 1800",
        ))
        .unwrap();
        let all = crate::catalogue::Catalogue::read(&game).unwrap();
        let of = |guid: i64| {
            let cfg = all
                .named()
                .find(|cfg| all.assets_of(cfg).first() == Some(&guid))
                .unwrap()
                .to_owned();
            (all.destroyed(&cfg).cloned(), cfg)
        };
        let (own, cfg) = of(1010278);
        println!("{cfg}: {own:?}");
        let own = own.unwrap();
        assert!(own.files[0].ends_with("harbor_generic_xpl_03.cfg") && own.count == [1, 2]);
        let turrets: Vec<_> = all
            .named()
            .filter(|cfg| all.destroyed(cfg).is_some_and(|own| own.turret.is_some()))
            .collect();
        let marked = turrets.iter().filter(|cfg| {
            crate::mounts::dummies(cfg, &game)
                .iter()
                .any(|own| own.0.to_lowercase().starts_with(TURRET))
        });
        let many = all.named().filter(|cfg| all.destroyed(cfg).is_some()).count();
        println!(
            "{many} files have some, {} name one for a turret, {} of them have the dummy",
            turrets.len(),
            marked.count()
        );
    }
}
