//! The dictionaries of the running program (`$ODICTICONS`, `$ODICTREGIONS`,
//! `$ODICTINPUTS`, `$ODICTOUTPUTS`, `$ODICTRARITYGUID`, `$ARRFREEAREATYPES`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A `Scripting.Dictionary`: the entries keep the order they were added in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OrderedMap<V> {
    entries: Vec<(String, V)>,
    index: HashMap<String, usize>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<V> OrderedMap<V> {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn get(&self, key: &str) -> Option<&V> {
        self.index
            .get(key)
            .map(|&position| &self.entries[position].1)
    }

    /// `DICTREPLACE`: remove an existing key (`Remove`) and append (`Add`).
    pub(super) fn replace(&mut self, key: &str, value: V) {
        if let Some(position) = self.index.remove(key) {
            self.entries.remove(position);
            for (offset, entry) in self.entries.iter().enumerate().skip(position) {
                self.index.insert(entry.0.clone(), offset);
            }
        }
        let position = self.entries.len();
        self.entries.push((key.to_owned(), value));
        self.index.insert(key.to_owned(), position);
    }

    /// `DICTADD`: insert only when the key is absent.
    pub(super) fn insert_if_absent(&mut self, key: &str, value: V) -> bool {
        if self.index.contains_key(key) {
            return false;
        }
        self.replace(key, value);
        true
    }

    pub(super) fn remove(&mut self, key: &str) -> Option<V> {
        let position = self.index.remove(key)?;
        let (_, value) = self.entries.remove(position);
        for (offset, entry) in self.entries.iter().enumerate().skip(position) {
            self.index.insert(entry.0.clone(), offset);
        }
        Some(value)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value))
    }
}

/// What the program knows about its objects: pictures (`$ODICTICONS`), regions,
/// inputs, producers, rarities and the types of free areas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconLibrary {
    // Shared, so that every window can hold a copy.
    pub(super) icons: Arc<OrderedMap<PathBuf>>,
    pub(super) regions: Arc<OrderedMap<String>>,
    pub(super) inputs: Arc<OrderedMap<String>>,
    pub(super) outputs: Arc<OrderedMap<String>>,
    pub(super) rarities: Arc<OrderedMap<String>>,
    pub(super) free_area_types: Vec<String>,
}

impl Default for IconLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl IconLibrary {
    /// Empty library with the initial `$ARRFREEAREATYPES = ["1", "-"]`
    /// (38884) before the cache bootstrap.
    pub fn new() -> Self {
        Self {
            icons: Arc::default(),
            regions: Arc::default(),
            inputs: Arc::default(),
            outputs: Arc::default(),
            rarities: Arc::default(),
            free_area_types: vec!["1".to_owned(), "-".to_owned()],
        }
    }

    /// `ADDICON` (60678): the picture of an object. The old one goes also when
    /// the file does not exist. Tells if the object has a picture now.
    pub fn add_icon(&mut self, id: &str, icon: &Path) -> bool {
        let icons = Arc::make_mut(&mut self.icons);
        icons.remove(id);
        let exists = icon.exists();
        if exists {
            icons.replace(id, icon.to_path_buf());
        }
        exists
    }

    /// The picture of an object (`DICTITEM($ODICTICONS, $GUID)`).
    pub fn icon_path(&self, id: &str) -> Option<&Path> {
        self.icons.get(id).map(PathBuf::as_path)
    }

    /// Number of icon dictionary entries.
    pub fn icons_len(&self) -> usize {
        self.icons.len()
    }

    /// Icon entries in dictionary order (insertion order, replaced keys moved
    /// to the end).
    pub fn icons(&self) -> impl Iterator<Item = (&str, &Path)> {
        self.icons.iter().map(|(key, path)| (key, path.as_path()))
    }

    /// `DICTREPLACE($ODICTREGIONS, $ID, $REGION)`.
    pub(super) fn replace_region(&mut self, guid: &str, region: &str) {
        Arc::make_mut(&mut self.regions).replace(guid, region.to_owned());
    }

    /// `DICTITEM($ODICTREGIONS, $GUID)`.
    pub fn region(&self, guid: &str) -> Option<&str> {
        self.regions.get(guid).map(String::as_str)
    }

    /// `DICTREPLACE($ODICTINPUTS, $ID, $INPUTS)` — e.g. `"1010017;000000"`.
    pub(super) fn replace_inputs(&mut self, guid: &str, inputs: &str) {
        Arc::make_mut(&mut self.inputs).replace(guid, inputs.to_owned());
    }

    /// `DICTITEM($ODICTINPUTS, $GUID)`.
    pub fn inputs(&self, guid: &str) -> Option<&str> {
        self.inputs.get(guid).map(String::as_str)
    }

    /// `DICTAPPENDITEM($ODICTOUTPUTS, $PRODUCT, $PRODUCER)` (38200–38213).
    ///
    /// The original compares parts of GUIDs (`StringInStr`), here whole ones.
    pub(super) fn append_output(&mut self, product: &str, producer: &str) {
        let outputs = Arc::make_mut(&mut self.outputs);
        if let Some(existing) = outputs.get(product).cloned() {
            if existing.split(';').any(|token| token == producer) {
                return;
            }
            let combined = format!("{existing};{producer}");
            outputs.replace(product, combined);
        } else {
            outputs.replace(product, producer.to_owned());
        }
    }

    /// Forget what a building makes and needs, before its new version is read:
    /// `DICTDELETEITEM($ODICTOUTPUTS, $GUID)` (38211, whole GUIDs only) and
    /// `DICTREMOVE($ODICTINPUTS, $GUID)` (53679).
    ///
    /// Among the producers of `kept`, the product it still makes, it keeps its
    /// place: the first producer of a region goes into production chains
    /// (48545). The original puts a saved factory behind all others (53678),
    /// so that saving the fishery makes chains name its copy for permits.
    pub(super) fn remove_producer(&mut self, guid: &str, kept: Option<&str>) {
        let made: Vec<(String, String)> = self
            .outputs
            .iter()
            .filter(|(product, _)| Some(*product) != kept)
            .filter(|(_, producers)| producers.split(';').any(|producer| producer == guid))
            .map(|(product, producers)| {
                let rest: Vec<&str> = producers
                    .split(';')
                    .filter(|entry| *entry != guid)
                    .collect();
                (product.to_owned(), rest.join(";"))
            })
            .collect();
        let outputs = Arc::make_mut(&mut self.outputs);
        for (product, rest) in made {
            if rest.is_empty() {
                outputs.remove(&product);
            } else {
                outputs.replace(&product, rest);
            }
        }
        Arc::make_mut(&mut self.inputs).remove(guid);
    }

    /// Rarity of an item (`$ODICTRARITYGUID`).
    pub fn rarity(&self, guid: &str) -> Option<&str> {
        self.rarities.get(guid).map(String::as_str)
    }

    /// `DICTREPLACE($ODICTRARITYGUID, $GUID, $RARITY)`.
    pub(super) fn replace_rarity(&mut self, guid: &str, rarity: &str) {
        Arc::make_mut(&mut self.rarities).replace(guid, rarity.to_owned());
    }

    /// A type of free area that the program did not know yet.
    pub(super) fn add_free_area_type(&mut self, value: &str) {
        let known = &mut self.free_area_types;
        if !known.iter().any(|one| one.eq_ignore_ascii_case(value)) {
            known.push(value.to_owned());
        }
    }
}
