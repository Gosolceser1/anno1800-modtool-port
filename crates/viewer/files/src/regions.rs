//! The region of an asset, and the light document (ambient) that a map of that region starts with.
//!
//! * An asset names its regions in AssociatedRegions: it, else the one it inherits from, else its template, else the
//!   default of the Building property in properties.xml.
//! * A MapTemplate names its TemplateRegion and its .a7t file, whose gamedata.data has GlobalAmbientName. The ambient of
//!   a region is that of its first map template in assets.xml.
//!
//! An asset stands in one light, so two choices are the viewer's own, and `Why` tells them: of several regions it takes
//! the one that the path names, else the first that has a map; an asset without a region is placed by its path alone.
//! What names a region are the folders of its own first map (`celtic`, `dlc06`) and, in Anno 117, the words of its piece
//! on the world map (`token_albion`). The region that is named most often wins, then the one named first. The name of
//! the file counts only when no folder names one.
//!
//! Not here: the ambient that a volcano of Anno 117 shows in each of its phases.
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::archive;
use crate::assets::{self, Reading, Wanted};
use crate::clock::{self, Clock};
use crate::game::{Game, Which};
use crate::wind::Turning;

const REGIONS: &str = "<AssociatedRegions>";
const PATIENCE: usize = 32; // how many parents of an asset are asked
const DOCUMENT: &str = "gamedata.data";
const AMBIENT: &str = "GlobalAmbientName";
/// Ids from here on are values, not nodes.
const VALUES: u16 = 0x8000;
/// How strongly the air over the ground of a province of Anno 117 shimmers.
const SHIMMER: &str = "<MirageEffectIntensity>";
/// What Anno 117 calls the template of all that goes on the sea.
const SWIMS: &str = "NavalUnit";

/// What said the region of an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The data: it is the only one.
    Only,
    /// The data has several; the path or their order decided.
    OneOf,
    /// The data has none; the path names it. The viewer's own choice: the game never asks, it has a map already.
    Path,
    /// Nothing names one: the region of the first map.
    First,
}

#[derive(Debug, Default)]
struct Entry {
    template: String,
    base: i64,
    regions: String,
    is_building: bool,
}

impl Entry {
    fn read(template: &str, base: i64, text: &str) -> Self {
        Self {
            template: template.into(),
            base,
            regions: values(text, REGIONS).next().unwrap_or("").into(),
            is_building: text.split("<Building").skip(1).any(|rest| {
                let rest = rest.trim_start();
                rest.strip_prefix('/').unwrap_or(rest).starts_with('>')
            }),
        }
    }
}

#[derive(Debug, Default)]
pub struct Regions {
    /// When the wind of the game turns. None: NOT FOUND.
    pub turning: Option<Turning>,
    has_pieces: bool,
    assets: HashMap<i64, Entry>,
    templates: HashMap<String, Entry>,
    default: String,
    /// The regions with their map files, both in the order of assets.xml.
    maps: Vec<(String, Vec<String>)>,
    /// The RegionID of a Region asset.
    ids: HashMap<i64, String>,
    /// The region of a session and the words of its piece on the world map.
    pieces: Vec<(i64, HashSet<String>)>,
    /// The region of a session and what it says about its air, in the order of assets.xml.
    airs: Vec<(i64, f64)>,
    /// Which region a word in a path names.
    owners: HashMap<String, String>,
    ambients: Mutex<HashMap<String, Option<String>>>,
}

/// What stands between each *tag* and the next one, without the space around it.
fn values<'a>(text: &'a str, tag: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(tag).skip(1).map(|rest| rest.split('<').next().unwrap_or("").trim())
}

fn first<'a>(text: &'a str, tag: &'a str) -> Option<&'a str> {
    values(text, tag).find(|one| !one.is_empty())
}

fn folder_of(which: Which) -> &'static str {
    match which {
        Which::Anno1800 => "data/config/export/main/asset/",
        Which::Anno117 => "data/base/config/export/",
    }
}

impl Regions {
    /// Those of the *game*, and its clock.
    pub fn open(game: &Game) -> Result<(Self, Option<Clock>), String> {
        Self::read(game, &game.together(&format!("{}assets.xml", folder_of(game.which)))?)
    }

    /// Read them, and the clock, from the text of assets.xml and the two files beside it.
    pub fn read(game: &Game, text: &[u8]) -> Result<(Self, Option<Clock>), String> {
        let folder = folder_of(game.which);
        let beside = |name: &str| {
            let bytes = game.bytes(&format!("{folder}{name}"))?;
            Ok::<_, String>(String::from_utf8_lossy(&bytes).into_owned())
        };
        let tags = [
            REGIONS,
            "<Building",
            "<TemplateRegion>",
            "<RegionID>",
            "<WorldMapAsset>",
            "<ChangeInterval>",
            SHIMMER,
            clock::TAG,
        ];
        let clock_bit = 1 << (tags.len() - 1);
        let tags = tags.join("\n");
        let wanted = Wanted::new(b"", tags.as_bytes()).ok_or("too many tags")?;
        let entries =
            assets::entries(text, &wanted, Reading::Bytes).ok_or("assets.xml: not readable")?;
        let part = |from: i64, to: i64| String::from_utf8_lossy(&text[from as usize..to as usize]);
        // Anno 1800's pieces are not named after their region.
        let mut found = Self { has_pieces: game.which == Which::Anno117, ..Self::default() };
        let mut clock = String::new();
        for one in &entries {
            let own = if one.tags == 0 { "".into() } else { part(one.start, one.end) };
            found.add(one.guid, &part(one.template_start, one.template_end), one.base, &own);
            if clock.is_empty() && one.tags & clock_bit != 0 {
                clock = own.into_owned();
            }
        }
        let properties = beside("properties.xml")?;
        let clock = Clock::read(&clock, &properties);
        if game.which == Which::Anno117 {
            found.turning = Turning::of_117(&properties);
        }
        found.add_templates(&beside("templates.xml")?, &properties);
        Ok((found, clock))
    }

    fn add(&mut self, guid: i64, template: &str, base: i64, text: &str) {
        self.assets.insert(guid, Entry::read(template, base, text));
        if template == "MapTemplate" {
            let Some((region, path)) =
                first(text, "<TemplateRegion>").zip(first(text, "<TemplateFilename>"))
            else {
                return;
            };
            let path = path.replace('\\', "/").to_lowercase();
            match self.maps.iter_mut().find(|(name, _)| name == region) {
                Some((_, paths)) => paths.push(path),
                None => self.maps.push((region.into(), vec![path])),
            }
        } else if template == "Region" {
            if let Some(name) = first(text, "<RegionID>") {
                self.ids.insert(guid, name.into());
            }
        } else if template == "WeatherFeature" && !self.has_pieces && self.turning.is_none() {
            self.turning = Turning::of_1800(text);
        } else if self.has_pieces && template.starts_with("Session") {
            let region = text.split("<Session>").skip(1).find_map(|rest| {
                let rest = rest.trim_start().strip_prefix("<Region>")?;
                rest.split('<').next()?.trim().parse().ok()
            });
            if let Some(region) = region {
                let strength = values(text, SHIMMER).find_map(|own| own.parse().ok());
                self.airs.push((region, strength.unwrap_or(0.0)));
            }
            let piece = values(text, "<WorldMapAsset>").find_map(|path| path.strip_suffix(".cfg"));
            if let Some((region, piece)) = region.zip(piece) {
                let name = piece.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
                let is_word =
                    |word: &&str| !word.is_empty() && word.chars().all(char::is_alphabetic);
                self.pieces
                    .push((region, name.split('_').filter(is_word).map(str::to_string).collect()));
            }
        }
    }

    /// The templates of templates.xml and the default of properties.xml; the last step of reading.
    fn add_templates(&mut self, templates: &str, properties: &str) {
        let mut open: Option<(&str, usize)> = None;
        let starts = templates.match_indices("<Template>").filter_map(|(at, tag)| {
            let rest = templates[at + tag.len()..].trim_start().strip_prefix("<Name>")?;
            let (name, _) = rest.split_once("</Name>")?;
            let is_name =
                !name.is_empty() && name.chars().all(|one| one.is_alphanumeric() || one == '_');
            is_name.then_some((name, at))
        });
        for next in starts.map(Some).chain([None]) {
            if let Some((name, from)) = open {
                let to = next.map_or(templates.len(), |(_, at)| at);
                self.templates.insert(name.into(), Entry::read(name, -1, &templates[from..to]));
            }
            open = next;
        }
        self.default = values(properties, REGIONS).next().unwrap_or("").into();
        self.owners = self.names();
    }

    /// The words that name a region: a folder of its first map, unless a map of another region lies in one of that
    /// name; and a word of its piece on the world map that no other region's piece has.
    fn names(&self) -> HashMap<String, String> {
        type Words = Vec<(String, HashSet<String>)>;
        let folders = |path: &String| {
            let mut parts: Vec<String> = path.split('/').map(str::to_string).collect();
            parts.pop();
            parts
        };
        let everywhere: Words = self
            .maps
            .iter()
            .map(|(name, paths)| (name.clone(), paths.iter().flat_map(folders).collect()))
            .collect();
        let own: Words = self
            .maps
            .iter()
            .map(|(name, paths)| (name.clone(), paths.iter().take(1).flat_map(folders).collect()))
            .collect();
        let mut pieces: Words = Vec::new();
        for (guid, words) in &self.pieces {
            let name = self.ids.get(guid).cloned().unwrap_or_else(|| guid.to_string());
            match pieces.iter_mut().find(|(own, _)| *own == name) {
                Some((_, own)) => own.extend(words.iter().cloned()),
                None => pieces.push((name, words.clone())),
            }
        }
        let mut found = HashMap::new();
        for (own, all) in [(&pieces, &pieces), (&own, &everywhere)] {
            for (region, words) in own.iter().filter(|(region, _)| self.has_map(region)) {
                for word in words {
                    if all.iter().filter(|(_, others)| others.contains(word)).count() == 1 {
                        found.insert(word.clone(), region.clone());
                    }
                }
            }
        }
        found
    }

    fn has_map(&self, region: &str) -> bool {
        self.maps.iter().any(|(name, _)| name == region)
    }

    fn split<'a>(&self, text: &'a str) -> Vec<&'a str> {
        text.split(';').map(str::trim).filter(|name| self.has_map(name)).collect()
    }

    /// The regions that the data gives an asset, those with a map only.
    pub fn of(&self, guid: i64) -> Vec<&str> {
        let (mut template, mut is_building, mut guid) = ("", false, guid);
        for _ in 0..PATIENCE {
            let Some(asset) = self.assets.get(&guid) else { break };
            if !asset.regions.is_empty() {
                return self.split(&asset.regions);
            }
            if template.is_empty() {
                template = &asset.template;
            }
            is_building |= asset.is_building;
            guid = asset.base;
        }
        let shared = self.templates.get(template);
        match shared {
            Some(shared) if !shared.regions.is_empty() => self.split(&shared.regions),
            _ if is_building || shared.is_some_and(|own| own.is_building) => {
                self.split(&self.default)
            }
            _ => Vec::new(),
        }
    }

    /// For each region that *path* names, how often, and how deep the first time.
    fn named_in(&self, path: &str) -> HashMap<&str, (usize, isize)> {
        let path = path.to_lowercase();
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let name = name.split('.').next().unwrap_or("");
        for parts in [folders.split('/').collect::<Vec<_>>(), vec![name]] {
            let mut found: HashMap<&str, (usize, isize)> = HashMap::new();
            for (depth, part) in parts.into_iter().enumerate() {
                let words: HashSet<&str> = part.split('_').chain([part]).collect();
                for region in words.into_iter().filter_map(|word| self.owners.get(word)) {
                    found.entry(region).or_insert((0, -(depth as isize))).0 += 1;
                }
            }
            if !found.is_empty() {
                return found;
            }
        }
        HashMap::new()
    }

    /// The region that the model *path* of the assets *guids* is shown in. None: the game has no map with a region.
    pub fn choose(&self, guids: &[i64], path: &str) -> Option<(&str, Why)> {
        let own: HashSet<&str> = guids.iter().flat_map(|&guid| self.of(guid)).collect();
        let by_path = self.named_in(path);
        let maps = || self.maps.iter().map(|(name, _)| name.as_str());
        let is_among = |name: &&str| match (own.is_empty(), by_path.is_empty()) {
            (false, _) => own.contains(name),
            (true, false) => by_path.contains_key(name),
            (true, true) => true,
        };
        // Of equal ones max_by_key takes the last, and the first is wanted.
        let named = |name: &&str| by_path.get(name).copied().unwrap_or((0, 0));
        let region =
            maps().filter(is_among).collect::<Vec<_>>().into_iter().rev().max_by_key(named)?;
        let why = match (own.len(), by_path.is_empty()) {
            (1, _) => Why::Only,
            (0, false) => Why::Path,
            (0, true) => Why::First,
            _ => Why::OneOf,
        };
        Some((region, why))
    }

    /// How strongly the air shimmers there (MirageEffectIntensity of Anno 117's provinces): what the first session of
    /// that region says, 0 when it says nothing.
    pub fn shimmer(&self, region: &str) -> f64 {
        let is_it = |guid: &i64| self.ids.get(guid).is_some_and(|name| name == region);
        self.airs.iter().find(|(guid, _)| is_it(guid)).map_or(0.0, |&(_, strength)| strength)
    }

    /// Whether that asset of Anno 117 goes on the sea: its template says so, or that of what it inherits from.
    pub fn swims(&self, guid: i64) -> bool {
        let mut own = self.assets.get(&guid);
        for _ in 0..PATIENCE {
            match own {
                Some(asset) if asset.template.is_empty() => own = self.assets.get(&asset.base),
                _ => break,
            }
        }
        own.is_some_and(|asset| asset.template == SWIMS)
    }

    /// The light document that the first readable map of *region* starts with. None: NOT FOUND.
    pub fn ambient(&self, game: &Game, region: &str) -> Option<String> {
        if let Some(known) = self.ambients.lock().ok().and_then(|own| own.get(region).cloned()) {
            return known;
        }
        let (_, paths) = self.maps.iter().find(|(name, _)| name == region)?;
        let found = paths.iter().find_map(|path| starts_with(&game.bytes(path).ok()?));
        if let Ok(mut own) = self.ambients.lock() {
            own.insert(region.into(), found.clone());
        }
        found
    }
}

/// GlobalAmbientName of a map file.
fn starts_with(map: &[u8]) -> Option<String> {
    let document = archive::inside(map, |name| name.to_lowercase().ends_with(DOCUMENT)).ok()??;
    let letters: Vec<u16> = value(&document, AMBIENT)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|two| u16::from_le_bytes([two[0], two[1]]))
        .collect();
    let name = String::from_utf16_lossy(&letters);
    let name = name.trim_matches('\0').trim().to_lowercase();
    (!name.is_empty()).then_some(name)
}

fn number<const N: usize>(document: &[u8], at: usize) -> Option<[u8; N]> {
    document.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn short(document: &[u8], at: usize) -> Option<u16> {
    number(document, at).map(u16::from_le_bytes)
}

fn long(document: &[u8], at: usize) -> Option<usize> {
    number(document, at).map(|own| u32::from_le_bytes(own) as usize)
}

/// The first value *name* of a tree of tags.
///
/// Version 3 (Anno 117) has records of a size and an id, with values filled up to 8 bytes; the place of the names is
/// the third number from the end. Version 1 (Anno 1800) has an id, then the size of a value in steps of 7 bits, and
/// names each followed by its id. The id 0 closes a node.
fn value<'a>(document: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let end = document.len();
    if number(document, end.checked_sub(4)?).map(i32::from_le_bytes)? == -3 {
        newer(document, long(document, end.checked_sub(12)?)?, name)
    } else {
        older(document, long(document, end - 4)?, name)
    }
}

fn newer<'a>(document: &'a [u8], names: usize, name: &str) -> Option<&'a [u8]> {
    let count = long(document, names)?;
    let texts = document.get(names + 4 + 2 * count..document.len().checked_sub(24)?)?;
    let place = texts.split(|&one| one == 0).take(count).position(|own| own == name.as_bytes())?;
    let wanted = usize::from(short(document, names + 4 + 2 * place)?);
    let mut at = 0;
    loop {
        let (size, id) = (long(document, at)?, long(document, at + 4)?);
        at += 8;
        if id == wanted {
            return document.get(at..at.checked_add(size)?);
        }
        at = at.checked_add(size.checked_next_multiple_of(8)?)?;
    }
}

fn older<'a>(document: &'a [u8], names: usize, name: &str) -> Option<&'a [u8]> {
    let closed = [name.as_bytes(), b"\0"].concat();
    let place = document.get(names..)?.windows(closed.len()).position(|own| own == closed)?;
    let wanted = short(document, names + place + closed.len())?;
    let mut at = 0;
    loop {
        let id = short(document, at)?;
        at += 2;
        let mut size = 0;
        if id >= VALUES {
            for shift in (0..u32::BITS).step_by(7) {
                let byte = *document.get(at)?;
                at += 1;
                size |= usize::from(byte & 0x7F) << shift;
                if byte < 0x80 {
                    break;
                }
            }
        }
        if id == wanted {
            return document.get(at..at + size);
        }
        at += size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// ANNO_GAMES: the folders of both games. Each says 2.4, 7.2, 19.8 and 22.8, on its own.
    #[test]
    #[ignore = "needs the games"]
    fn the_sun_rises_and_sets_as_the_games_say() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let clock = Regions::open(&game).unwrap().1.unwrap();
            let parts = [2.3, 2.5, 7.3, 19.9, 22.9].map(|hour| clock.period(hour).part);
            use clock::Part::{Day, Night, Sunrise, Sunset};
            assert_eq!(parts, [Night, Sunrise, Day, Sunset, Night], "{:?}", game.which);
            println!("{:?}: a day takes {:?} s", game.which, clock.day);
            assert!(clock.day.is_some());
            for (name, hour) in &clock.times {
                println!("{:?} {name} {hour:.2}: {:?}", game.which, clock.period(*hour));
            }
        }
    }

    /// Node 2 with a long value 0x8004, which holds the id that is looked for, and the ambient 0x8002.
    fn older_document() -> Vec<u8> {
        let text = wide("Some_Sky");
        let mut own =
            [&[1, 0x80, 4, 0, 0, 0, 0, 2, 0, 4, 0x80, 0xC8, 1][..], &[2, 0x80].repeat(100)]
                .concat();
        own.extend([2, 0x80, text.len() as u8]);
        own.extend(text);
        own.extend([0; 10]);
        let names = own.len() as u32;
        own.extend(b"\x01GlobalAmbientName\0\x02\x80");
        own.extend(names.to_le_bytes());
        own
    }

    fn newer_document() -> Vec<u8> {
        let mut own = Vec::new();
        for (id, bytes) in
            [(0x8001_u32, vec![0; 4]), (2, vec![]), (0x8002, wide("Sky_1")), (0, vec![])]
        {
            own.extend((bytes.len() as u32).to_le_bytes());
            own.extend(id.to_le_bytes());
            own.extend(&bytes);
            own.resize(own.len().next_multiple_of(8), 0);
        }
        let names = own.len() as u32;
        own.extend(b"\x02\0\0\0\x01\x80\x02\x80Version\0GlobalAmbientName\0");
        for number in [0, 0, 0, names, 8, -3_i32 as u32] {
            own.extend(number.to_le_bytes());
        }
        own
    }

    #[test]
    fn each_game_writes_the_ambient_in_its_own_way() {
        assert_eq!(value(&older_document(), AMBIENT), Some(&wide("Some_Sky")[..]));
        assert_eq!(value(&newer_document(), AMBIENT), Some(&wide("Sky_1")[..]));
        for document in [older_document(), newer_document(), Vec::new()] {
            assert_eq!(value(&document, "Missing"), None);
        }
    }

    fn table(has_pieces: bool) -> Regions {
        let mut own = Regions { has_pieces, ..Regions::default() };
        for (guid, region, path) in [
            (1, "North", "data/base/maps/north/a.a7t"),
            (2, "South", "data/base/maps/south/b.a7t"),
            (3, "South", "data/dlc9/maps/south/c.a7t"),
        ] {
            let text = format!(
                "<TemplateFilename>{path}</TemplateFilename><TemplateRegion>{region}</TemplateRegion>"
            );
            own.add(guid, "MapTemplate", -1, &text);
        }
        own.add(4, "Region", -1, "<RegionID>South</RegionID>");
        own.add(5, "Region", -1, "<Name>no id</Name>");
        for (guid, region, piece, air) in
            [(6, 4, "token_summer_01", SHIMMER), (7, 5, "token_winter_02", "<Other>")]
        {
            let text = format!(
                "<Session><Region>{region}</Region><WorldMapAsset>data/ui/{piece}.cfg</WorldMapAsset></Session>\
                 {air}0.75</MirageEffectIntensity>"
            );
            own.add(guid, "SessionModerate", -1, &text);
        }
        own.add(10, "House", -1, "<AssociatedRegions>South</AssociatedRegions>");
        own.add(11, "", 10, "");
        for (guid, template) in [(12, "Ruin"), (13, "Wall"), (14, "Prop")] {
            own.add(guid, template, -1, "");
        }
        own.add_templates(
            "<Template><Name>Ruin</Name><AssociatedRegions>Meta;South</AssociatedRegions></Template>\
             <Template><Name>Wall</Name><Building /></Template><Template><Name>Prop</Name><Mesh /></Template>",
            "<AssociatedRegions>South;North</AssociatedRegions>",
        );
        own
    }

    #[test]
    fn a_region_comes_from_the_asset_its_parent_its_template_or_the_default() {
        let own = table(true);
        assert_eq!([10, 11, 12].map(|guid| own.of(guid)), [["South"]; 3]);
        assert_eq!(own.of(13), ["South", "North"]);
        assert!(own.of(14).is_empty() && own.of(99).is_empty());
    }

    #[test]
    fn the_air_shimmers_as_the_first_session_of_a_region_says() {
        let mut own = table(true);
        own.add(8, "Session", -1, "<Session><Region>4</Region></Session><MirageEffectIntensity>2<");
        own.add(9, "Region", -1, "<RegionID>North</RegionID>");
        own.add(15, "Session", -1, "<Session><Region>9</Region></Session>");
        own.add(
            16,
            "Session",
            -1,
            "<Session><Region>9</Region></Session><MirageEffectIntensity>3<",
        );
        assert_eq!(["South", "North", "West"].map(|region| own.shimmer(region)), [0.75, 0.0, 0.0]);
        assert_eq!(table(false).shimmer("South"), 0.0);
    }

    #[test]
    fn a_ship_is_known_by_its_template_or_that_of_its_parent() {
        let mut own = table(true);
        for (guid, template, base) in
            [(20, SWIMS, -1), (21, "", 20), (22, "", 21), (23, "House", 20)]
        {
            own.add(guid, template, base, "");
        }
        assert_eq!(
            [20, 21, 22, 23, 99].map(|guid| own.swims(guid)),
            [true, true, true, false, false]
        );
    }

    #[test]
    fn the_path_picks_where_the_data_leaves_a_choice() {
        let own = table(true);
        assert_eq!(own.choose(&[10], "data/base/graphics/north/a.cfg"), Some(("South", Why::Only)));
        for (path, region) in [
            ("data/base/graphics/south/a.cfg", "South"),
            ("data/dlc9/graphics/props/a.cfg", "North"),
            ("data/base/graphics/north_south/a.cfg", "North"),
            ("data/base/graphics/skin_south/north/a.cfg", "South"),
            ("data/base/graphics/fence_summer/a_01.cfg", "South"),
            ("data/base/graphics/north/house_south_01.cfg", "North"),
            ("data/base/graphics/props/house_south_01.cfg", "South"),
            ("data/base/graphics/props/a.cfg", "North"),
        ] {
            for guids in [&[13][..], &[]] {
                assert_eq!(own.choose(guids, path).unwrap().0, region, "{path} {guids:?}");
            }
        }
    }

    #[test]
    fn pieces_of_the_world_map_name_a_region_in_anno_117_only() {
        let path = "data/base/graphics/fence_summer/a_01.cfg";
        assert_eq!(table(true).choose(&[], path), Some(("South", Why::Path)));
        assert_eq!(table(false).choose(&[], path), Some(("North", Why::First)));
        // "token" is on both pieces, so it names neither.
        assert_eq!(
            table(true).choose(&[], "data/base/graphics/token/a.cfg"),
            Some(("North", Why::First))
        );
        assert_eq!(Regions::default().choose(&[], path), None);
    }
}
