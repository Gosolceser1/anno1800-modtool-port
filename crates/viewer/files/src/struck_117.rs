//! Which effect Anno 117 shows where a projectile hits something. The rule, 0x143bc65c0: the `MaterialType` of what is hit
//! (0x143bc63f0) leads through `ImpactMaterialTable` to one of six lists of the projectile, and one file of that is drawn
//! by lot. An empty list shows nothing. For a thing without a material the game asks the ground, which no object has here.
use std::collections::HashMap;

use crate::cfg::{Node, resolved};

const NOTHING: &str = "none"; // the name of the material that says nothing

/// What one asset says of it, all names in lower case.
#[derive(Clone, Debug, Default)]
pub struct Said {
    material: Option<String>,
    /// The kind of hit by the material.
    table: HashMap<String, String>,
    /// The files by the kind of hit.
    files: HashMap<String, Vec<String>>,
}

impl Said {
    pub fn of(values: Option<&Node>) -> Self {
        let Some(values) = values else { return Self::default() };
        let under = |names: &[&str]| names.iter().try_fold(values, |own, name| own.child(name));
        let table = under(&["unitfeature", "projectileconfig", "impactmaterialtable"]);
        let kinds = table.into_iter().flat_map(|own| &own.children);
        let lists = under(&["projectile", "impacteffects", "impacteffects"]);
        let files = |own: &Node| -> Vec<String> {
            let all = own.child("variations").into_iter().flat_map(|own| &own.children);
            all.filter_map(|own| own.child("impactconfigfile"))
                .map(|own| resolved("", &own.text))
                .collect()
        };
        Self {
            material: under(&["soundemitter", "materialtype"]).map(|own| own.text.to_lowercase()),
            table: kinds
                .map(|own| (own.name.clone(), own.value("impactmaterial").to_lowercase()))
                .collect(),
            files: lists
                .into_iter()
                .flat_map(|own| &own.children)
                .map(|own| (own.name.clone(), files(own)))
                .collect(),
        }
    }

    /// Take from *other* what this does not say itself.
    pub fn fills(&mut self, other: &Self) {
        self.material = self.material.take().or_else(|| other.material.clone());
        for (material, kind) in &other.table {
            self.table.entry(material.clone()).or_insert_with(|| kind.clone());
        }
        for (kind, files) in &other.files {
            self.files.entry(kind.clone()).or_insert_with(|| files.clone());
        }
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

/// The kind of hit of a material that the table does not name: `ImpactMaterialTable` in the properties.
pub fn usual(properties: &Node) -> Option<String> {
    let own = properties.find("impactmaterialtable")?.value("impactmaterial");
    (!own.is_empty()).then(|| own.to_lowercase())
}

/// The table alone, out of the *assets*: the one that has it shows no model. None: it is not there.
pub fn table(assets: &[u8]) -> Option<Said> {
    let (from, until) = (b"<ImpactMaterialTable>", b"</ImpactMaterialTable>");
    let find = |own: &[u8], what: &[u8]| own.windows(what.len()).position(|part| part == what);
    let begins = find(assets, from)?;
    let ends = begins + find(&assets[begins..], until)? + until.len();
    let text = String::from_utf8_lossy(&assets[begins..ends]);
    let text = format!(
        "<values><unitfeature><projectileconfig>{text}</projectileconfig></unitfeature></values>"
    );
    Some(Said::of(Node::read(&text).child("values")))
}

/// Of all assets.
#[derive(Debug, Default)]
pub struct Struck {
    /// By the .cfg of the object.
    materials: HashMap<String, String>,
    table: HashMap<String, String>,
    usual: Option<String>,
    projectiles: HashMap<i64, HashMap<String, Vec<String>>>,
}

impl Struck {
    /// *usual*: see there.
    pub fn new(usual: Option<String>) -> Self {
        Self { usual, ..Self::default() }
    }

    /// An asset with those .cfg *files*; *said* holds what its bases and its template say too.
    pub fn takes(&mut self, guid: i64, files: &[String], said: Said) {
        if let Some(own) = said.material.filter(|own| own != NOTHING) {
            for file in files {
                self.materials.entry(file.clone()).or_insert_with(|| own.clone());
            }
        }
        if !said.table.is_empty() {
            self.table = said.table;
        }
        if !said.files.is_empty() {
            self.projectiles.insert(guid, said.files);
        }
    }

    pub fn material(&self, cfg: &str) -> Option<&str> {
        self.materials.get(&cfg.to_lowercase()).map(String::as_str)
    }

    /// The same for the object with this .cfg and every projectile that shows something there.
    pub fn by_projectile(&self, cfg: &str) -> HashMap<i64, Vec<String>> {
        let own = self.projectiles.keys().map(|&own| (own, self.files(own, cfg).to_vec()));
        own.filter(|own| !own.1.is_empty()).collect()
    }

    /// The files of which the game draws one when that *projectile* hits the object with this .cfg. Empty: it shows none,
    /// or the object has no material of its own.
    pub fn files(&self, projectile: i64, cfg: &str) -> &[String] {
        let kind = self.material(cfg).and_then(|own| self.table.get(own).or(self.usual.as_ref()));
        let lists = self.projectiles.get(&projectile);
        kind.zip(lists).and_then(|(kind, lists)| lists.get(kind)).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_material_leads_to_the_files() {
        let read = |text: &str| Said::of(Node::read(text).child("values"));
        let list = |kind: &str, file: &str| {
            format!(
                "<{kind}><Variations><Item><ImpactConfigFile>data/{file}.cfg</ImpactConfigFile></Item></Variations></{kind}>"
            )
        };
        let lists = |own: String| {
            read(&format!(
                "<Values><Projectile><ImpactEffects><ImpactEffects>{own}</ImpactEffects></ImpactEffects></Projectile></Values>"
            ))
        };
        let mut stone = lists(list("Stone", "b"));
        stone.fills(&lists(list("Stone", "a") + &list("Ground", "g")));
        let mut own = Struck::new(Some("ground".into()));
        own.takes(1, &[], stone);
        let table = "<BLDBrick><ImpactMaterial>Stone</ImpactMaterial></BLDBrick><BLDWood><ImpactMaterial>Wood</ImpactMaterial></BLDWood>";
        own.takes(2, &[], read(&format!("<Values><UnitFeature><ProjectileConfig><ImpactMaterialTable>{table}</ImpactMaterialTable></ProjectileConfig></UnitFeature></Values>")));
        for (guid, material) in [(3, "BLDBrick"), (4, "BLDWood"), (5, "BLDMud"), (6, "NONE")] {
            let said = read(&format!(
                "<Values><SoundEmitter><MaterialType>{material}</MaterialType></SoundEmitter></Values>"
            ));
            own.takes(guid, &[format!("{guid}.cfg")], said);
        }
        assert_eq!(own.files(1, "3.cfg"), ["data/b.cfg"]);
        assert_eq!(own.files(1, "5.cfg"), ["data/g.cfg"]); // the table does not name it
        assert!(own.files(1, "4.cfg").is_empty()); // the projectile has none for wood
        assert!(own.files(1, "6.cfg").is_empty() && own.material("6.cfg").is_none());
    }

    /// Reads the installed game.
    #[test]
    #[ignore]
    fn the_stone_of_an_onager_hits_every_building() {
        const STONE: i64 = 26295; // "Projectile Big Stone"
        let game = std::path::Path::new(
            "C:/Program Files (x86)/Steam/steamapps/common/Anno 117 - Pax Romana",
        );
        let game = crate::game::Game::open(game).unwrap();
        let all = crate::catalogue::Catalogue::read(&game).unwrap();
        let mut many: std::collections::BTreeMap<_, usize> = Default::default();
        for cfg in all.named() {
            let files = all.struck().files(STONE, cfg);
            assert!(files.iter().all(|own| game.has(own)), "{cfg}: {files:?}");
            *many.entry((all.struck().material(cfg), files.to_vec())).or_default() += 1;
        }
        many.iter().for_each(|own| println!("{own:?}"));
        assert!(many.keys().any(|own| own.0 == Some("bldwood") && own.1[0].contains("wood")));
        assert!(many.keys().any(|own| own.0 == Some("bldstone") && own.1[0].contains("stone")));
    }
}
