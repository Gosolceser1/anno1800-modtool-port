//! A flat piece of the ground of a shipped island, as its files say it: which materials lie where, what colours them,
//! and what the materials are. Both games have the same files, but for the material map: Anno 1800 has it whole in the
//! island's own file, Anno 117 has a small one there and the large one beside it (`materialmaps/0`, read as
//! R16G16_UINT, two halves of the same 32 bits).
//!
//! Which island and which piece of it is this program's choice, no rule of the games: of the islands that
//! assets.xml has for a region (RandomIsland) the piece with the commonest ground (`land_place`).
//! A region without such assets (Egypt) takes the maps whose folders name it.
use crate::cfg::Node;
use crate::filedb::{self, Entry};
use crate::game::{Game, Which};
use crate::land_place::{self, Common, Seen};
use crate::operands::place;
use crate::program::Program;

/// So many materials share a texel, five bits each for the number and for the share.
pub const SLOTS: usize = 6;
pub(crate) const FIVE: u32 = 31;
/// The piece is the middle of one of so many metres, where the island has that: so the ground of a region stays the
/// same however much of it is asked for.
const BROAD: f64 = 64.0;
/// So many islands are looked at for it, from the whole list of the region.
const PATIENCE: usize = 12;
/// By so many cores.
const CORES: usize = 4;
/// Beside a .dds with the header of DirectX 10.
const HEADER: usize = 148;

/// Anno 1800: the set of an island that names none. The reader of an island's ground (0x141dd6890) hands this path to
/// the reader of the text MaterialSetFileName as what it says when it is not there; 98 of 301 islands leave it out.
/// Found again by the name MaterialSetFileName, which stands 27 bytes further on.
const USUAL: (u64, &str, usize) = (0x1_41DD_6FFB, "488d15????????488d4d8fe8????????904c8d87b80200004c8bc8", 7);

/// A material of the ground, in the order in which the games paint them: first those without grit, each group in the
/// order of the set (Anno 1800: the two loops of 0x141de6d00, at 0x141de6f59 and 0x141de70be).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    pub number: u8,
    /// Shipped files.
    pub diffuse: Option<String>,
    pub height: Option<String>,
    pub gloss: Option<String>,
    pub normal: Option<String>,
    /// So many metres one picture covers.
    pub repeats: f64,
    pub sharpness: f64,
    /// GritDirection and GritSlopeThreshold of one that lies only on some slopes.
    pub grit: Option<[f64; 2]>,
    /// Anno 117: the heights of black and white in metres, and whether they are added to what is below.
    pub heights: [f64; 2],
    pub adds: bool,
    /// GroundType: which small plants and grass grow on it, by the names in prop_sets.xml. "": it says nothing.
    pub ground: String,
}

/// A page of the colours: 16 metres of the island each.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// Where it begins, in metres.
    pub at: [f64; 2],
    /// A .dds.
    pub file: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Land {
    pub island: String,
    /// Where the piece begins on the island, x and z, and how wide it is, in metres.
    pub start: [f64; 2],
    pub wide: f64,
    /// A texel of the material map in metres, how many there are along the island, and all of the island.
    texel: f64,
    side: usize,
    block: usize,
    numbers: Vec<u32>,
    shares: Vec<u32>,
    /// Of each texel the materials that are on it or on one that is mixed with it, a bit each.
    near: Vec<u32>,
    pub paints: Vec<Paint>,
    pub pages: Vec<Page>,
    pub page_wide: f64,
    /// VegetationPropSetName of the island: the set of prop_sets.xml from which it has its small plants.
    pub plants: Option<String>,
}

pub(crate) fn number(nodes: &[Entry], name: &str) -> Option<usize> {
    let own = filedb::bytes(nodes, name)?;
    let own = own.iter().rev().try_fold(0_usize, |all, &own| all.checked_mul(256)?.checked_add(own.into()));
    own.filter(|own| *own > 0)
}

pub(crate) fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|own| u32::from_le_bytes(*own)).collect()
}

/// The islands of a *region*, in the order of assets.xml.
fn islands(game: &Game, region: &str, is_of: impl Fn(&str) -> bool) -> Result<Vec<String>, String> {
    let assets = match game.which {
        Which::Anno1800 => "data/config/export/main/asset/assets.xml",
        Which::Anno117 => "data/base/config/export/assets.xml",
    };
    let text = game.together(assets)?;
    let text = String::from_utf8_lossy(&text);
    let of = |own: &str, tag: &str| {
        let own = own.split_once(&format!("<{tag}>"))?.1.split_once('<')?.0;
        Some(own.trim().to_lowercase())
    };
    let named = text.split("<RandomIsland>").skip(1).filter_map(|own| {
        let own = own.split("</RandomIsland>").next()?;
        let is_normal = of(own, "IslandType")? == "normal";
        let is_here = of(own, "IslandRegion")? == region.to_lowercase();
        of(own, "FilePath").filter(|own| is_normal && is_here && game.has(own))
    });
    let mut found: Vec<String> = named.collect();
    if found.is_empty() {
        let own = game.names().filter(|own| own.ends_with(".a7m") && own.contains("/pool/") && is_of(own));
        found = own.map(str::to_owned).collect();
        found.sort();
    }
    Ok(found)
}

/// The materials of a set, a shipped .xml.
fn paints(game: &Game, set: &str) -> Result<Vec<Paint>, String> {
    let read = |name: &str| Ok::<_, String>(Node::read(&String::from_utf8_lossy(&game.bytes(name)?)));
    let root = read(set)?;
    let set = root.find("materialset").unwrap_or(&root);
    let mut found = Vec::new();
    for own in set.children.iter().filter(|own| own.name == "material" && own.value("type") == "0") {
        let lacks = |what: &str| format!("{what} of a material of the ground");
        let of = |name: &str| own.number(name).ok_or_else(|| lacks(name));
        let named = own.value("filename").replace('\\', "/").to_lowercase();
        let file = read(&named)?;
        let file = file.find("material").unwrap_or(&file);
        let picture = |name: &str| game.pick(&file.value(name).replace('\\', "/").to_lowercase());
        let has_grit = own.value("gritenabled") == "1";
        found.push(Paint {
            number: of("id")? as u8,
            diffuse: picture("diffusefilename"),
            height: picture("heightfilename"),
            gloss: picture("specfilename"),
            normal: picture("normalfilename"),
            repeats: of("repetition").ok().filter(|own| *own > 0.0).ok_or_else(|| lacks("repetition"))?,
            sharpness: of("alphasharpness")?,
            grit: has_grit.then(|| Ok::<_, String>([of("gritdirection")?, of("gritslopethreshold")?])).transpose()?,
            heights: match game.which {
                Which::Anno117 => [of("displacementfloor")?, of("displacementceil")?],
                Which::Anno1800 => [0.0; 2],
            },
            adds: own.value("displacementadd") == "1",
            ground: own.value("groundtype").to_owned(),
        });
    }
    found.sort_by_key(|own| own.grit.is_some());
    Ok(found)
}

impl Land {
    /// A piece of *wide* metres of the ground of that *region*. *is_of*: whether the path of a map names it.
    /// Err: what was NOT FOUND.
    pub fn of(game: &Game, region: &str, wide: f64, is_of: impl Fn(&str) -> bool) -> Result<Self, String> {
        // Not the first ones: they are all small, with rivers and rocks everywhere.
        let all = islands(game, region, is_of)?;
        let some = all.len().min(PATIENCE);
        let names: Vec<String> = (0..some).map(|own| all[own * all.len() / some].clone()).collect();
        let look = |name: &String| {
            let file = land_file(game, name)?;
            let seen = seen_of(game, &file).map_err(|why| format!("{why} of {name}"))?;
            Ok::<_, String>((name.clone(), file, seen))
        };
        // A few at a time: each holds the files of an island.
        let found: Vec<_> = std::thread::scope(|scope| {
            let some = names.chunks(names.len().div_ceil(CORES).max(1));
            let works: Vec<_> =
                some.map(|some| scope.spawn(move || some.iter().map(look).collect::<Vec<_>>())).collect();
            let failed = |_| vec![Err("some islands of the region: this program itself failed at them".to_owned())];
            works.into_iter().flat_map(|own| own.join().unwrap_or_else(failed)).collect()
        });
        let (all, why): (Vec<_>, Vec<_>) = found.into_iter().partition(Result::is_ok);
        let all: Vec<_> = all.into_iter().flatten().collect();
        let mut common = Common::default();
        all.iter().for_each(|own| common.adds(&own.2));
        let broad = wide.max(BROAD);
        for broad in [broad, wide] {
            let places = all.iter().filter_map(|own| Some((own, own.2.best(&common, broad)?)));
            // Of equal ones the first.
            let best = places.reduce(|one, next| if next.1.1 > one.1.1 { next } else { one });
            if let Some(((name, file, _), (at, _))) = best {
                let start = at.map(|own| own as f64 + ((broad - wide) / 2.0).floor());
                return Self::cut(game, name.clone(), file, start, wide);
            }
        }
        let lacks = || format!("an island of the region {region} with dry land of {wide} m");
        Err(why.into_iter().find_map(Result::err).unwrap_or_else(lacks))
    }

    fn cut(game: &Game, island: String, file: &[u8], start: [f64; 2], wide: f64) -> Result<Self, String> {
        let all = filedb::read(file).ok_or("the ground of an island")?;
        let own = filedb::child(&all, "Terrain").ok_or("Terrain of an island")?;
        let lacks = |name: &str| format!("{name} of {island}");
        let of = |name: &str| number(own, name).ok_or_else(|| lacks(name));
        let (size, unit) = metres(own).ok_or_else(|| lacks("GridWidth"))?;
        let (folder, file) = island.rsplit_once('/').ok_or_else(|| lacks("the folder"))?;
        let beside = format!("{folder}/_gamedata/{}", file.trim_end_matches(".a7m"));
        let (side, block) = (of("MaterialMapWidth")?, of("MaterialIDBlockSize")?);
        let map = |own_name: &str, file: &str, side: usize| {
            let own = match game.which {
                Which::Anno1800 => words(filedb::bytes(own, own_name).ok_or_else(|| lacks(own_name))?),
                Which::Anno117 => {
                    let name = format!("{beside}/materialmaps/0/{file}.dds");
                    words(game.bytes(&name)?.get(HEADER..).ok_or_else(|| lacks(file))?)
                }
            };
            (own.len() == side * side).then_some(own).ok_or_else(|| lacks(&format!("the size of {own_name}")))
        };
        let set = set_of(game, own).ok_or_else(|| lacks("MaterialSetFileName"))?;
        let page_wide = of("TintPageSize")? as f64 * unit;
        let numbers = map("MaterialIDs2", "matid", side / block)?;
        let shares = map("MaterialAlphas2", "matalpha", side)?;
        let ends = start.map(|own| [(own / page_wide) as usize, ((own + wide) / page_wide) as usize]);
        let mut places = Vec::new();
        for z in ends[1][0]..=ends[1][1] {
            places.extend((ends[0][0]..=ends[0][1]).map(|x| [x, z]));
        }
        // A page that is not there colours nothing.
        let page = |&[x, z]: &[usize; 2]| {
            let file = game.bytes(&format!("{beside}/tintmaps/0/{x}x{z}.dds")).ok()?;
            Some(Page { at: [x, z].map(|own| own as f64 * page_wide), file })
        };
        let pages = places.iter().filter_map(page).collect();
        let mut own = Self {
            start,
            wide,
            texel: size / side as f64,
            side,
            block,
            numbers,
            shares,
            near: Vec::new(),
            paints: paints(game, &set)?,
            pages,
            page_wide,
            plants: plants_of(game, &island),
            island,
        };
        let mut paints = std::mem::take(&mut own.paints);
        paints.retain(|paint| own.is_there(paint.number));
        own.paints = paints;
        own.near = own.nearby();
        Ok(own)
    }

    /// That material on the texel of the place, 0 to 1.
    fn share(&self, material: u8, x: i64, z: i64) -> f64 {
        let on = |own: i64| own.clamp(0, self.side as i64 - 1) as usize;
        let (x, z) = (on(x), on(z));
        let numbers = self.numbers[z / self.block * (self.side / self.block) + x / self.block];
        let shares = self.shares[z * self.side + x];
        let slots = (0..SLOTS).filter(|slot| numbers >> (5 * slot) & FIVE == u32::from(material));
        slots.map(|slot| f64::from(shares >> (5 * slot) & FIVE) / f64::from(FIVE)).sum()
    }

    fn nearby(&self) -> Vec<u32> {
        let ends = self.start.map(|own| (own / self.texel) as usize);
        let wide = (self.wide / self.texel).ceil() as usize + 2;
        let mut found = vec![0; self.side * self.side];
        let last = self.side - 1;
        for (z, x) in (0..wide * wide).map(|at| (at / wide, at % wide)) {
            // Both games mix at most the texel before a place and the two beyond it.
            let (x, z) = ((ends[0] + x).saturating_sub(1).min(last), (ends[1] + z).saturating_sub(1).min(last));
            let around = (0..16).map(|at| [x as i64 + at % 4 - 1, z as i64 + at / 4 - 1]);
            let bits = around.map(|[x, z]| {
                let is_there = |own: &&Paint| self.share(own.number, x, z) > 0.0;
                self.paints.iter().filter(is_there).fold(0, |bits, own| bits | 1 << own.number)
            });
            found[z * self.side + x] = bits.fold(0, |all, own| all | own);
        }
        found
    }

    /// The materials that can be at that place, a bit each by their numbers.
    pub fn may_be(&self, at: [f64; 2]) -> u32 {
        let [x, z] = at.map(|own| ((own / self.texel).max(0.0) as usize).min(self.side - 1));
        self.near[z * self.side + x]
    }

    /// How far that place on the island is from the texel before it to the next.
    pub fn away(&self, at: [f64; 2]) -> [f64; 2] {
        at.map(|own| (own / self.texel).fract())
    }

    /// The shares of a material in the texels around that place, counted from the one before it.
    pub fn around(&self, material: u8, at: [f64; 2]) -> impl Fn(i64, i64) -> f64 + '_ {
        let first = at.map(|own| (own / self.texel).floor() as i64);
        move |x, z| self.share(material, first[0] + x, first[1] + z)
    }

    /// The GroundType of the material that covers most of that place, seen from above, as `csPropGenerateExecute` of
    /// prop_generate.fx looks for it: from the uppermost down each has its coverage of what those above leave, and the
    /// largest counts. "": no material, or it says none.
    pub fn ground(&self, at: [f64; 2]) -> &str {
        let [x, z] = self.away(at);
        let mut found = (0.0, "");
        let mut left = 1.0;
        for own in self.paints.iter().rev() {
            let share = self.around(own.number, at);
            let row = |z: i64| share(0, z) * (1.0 - x) + share(1, z) * x;
            let coverage = row(0) * (1.0 - z) + row(1) * z;
            if left * coverage > found.0 {
                found = (left * coverage, own.ground.as_str());
            }
            left *= 1.0 - coverage;
        }
        found.1
    }

    fn is_there(&self, material: u8) -> bool {
        let ends = self.start.map(|own| (own / self.texel) as i64);
        let wide = (self.wide / self.texel) as i64;
        let mut all = (0..=wide).flat_map(|z| (0..=wide).map(move |x| [ends[0] + x, ends[1] + z]));
        all.any(|[x, z]| self.share(material, x, z) > 0.0)
    }
}

/// The set of small plants that an island names in GameSessionManager > SessionSettings.
fn plants_of(game: &Game, island: &str) -> Option<String> {
    let file =
        crate::archive::inside(&game.bytes(island).ok()?, |own| own == "gamedata.data").ok()??;
    let all = filedb::read(&file)?;
    let own = filedb::child(filedb::child(&all, "GameSessionManager")?, "SessionSettings")?;
    let name = String::from_utf8(filedb::bytes(own, "VegetationPropSetName")?.to_vec()).ok()?;
    Some(name.trim_end_matches('\0').to_owned()).filter(|own| !own.is_empty())
}

/// The file of the materials of an island.
fn set_of(game: &Game, own: &[Entry]) -> Option<String> {
    let set = match filedb::bytes(own, "MaterialSetFileName") {
        Some(set) => {
            let set: Vec<u16> = set.as_chunks::<2>().0.iter().map(|own| u16::from_le_bytes(*own)).collect();
            String::from_utf16_lossy(&set)
        }
        None => usual(game)?,
    };
    Some(set.trim_end_matches('\0').replace('\\', "/").to_lowercase())
}

/// The set of an island that names none; Anno 117 has another way, and all of its islands name one.
fn usual(game: &Game) -> Option<String> {
    if game.which != Which::Anno1800 {
        return None;
    }
    let program = Program::open(&game.exe()).ok()?;
    let (at, code) = program.located(USUAL.0, USUAL.1)?;
    program.wide_text(place(at, &code, USUAL.2, USUAL.2)?)
}

fn land_file(game: &Game, island: &str) -> Result<Vec<u8>, String> {
    let own = crate::archive::inside(&game.bytes(island)?, |own| own == "rd3d.data")?;
    own.ok_or_else(|| format!("rd3d.data in {island}"))
}

/// How many metres an island is wide, and one step of its grid.
pub(crate) fn metres(own: &[Entry]) -> Option<(f64, f64)> {
    let unit: [u8; 4] = filedb::bytes(own, "UnitScale")?.try_into().ok()?;
    let unit = f64::from(f32::from_le_bytes(unit));
    let wide = number(own, "GridWidth")?;
    Some((wide as f64 * unit, unit))
}

/// What one sees on the ground of an island.
fn seen_of(game: &Game, bytes: &[u8]) -> Result<Seen, String> {
    let all = filedb::read(bytes).ok_or("the ground")?;
    let own = filedb::child(&all, "Terrain").ok_or("Terrain")?;
    let paints = paints(game, &set_of(game, own).ok_or("the set")?)?;
    let order: Vec<_> = paints.into_iter().map(|own| (own.number, own.diffuse.unwrap_or_default())).collect();
    land_place::seen(own, &order)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the games: ANNO_GAMES"]
    fn each_region_has_a_piece() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let rules = crate::land_rules::LandRules::read(&game).unwrap();
            println!("{rules:?}");
            let regions: &[(&str, &str)] = match game.which {
                Which::Anno1800 => &[("Moderate", ""), ("Colony01", ""), ("Arctic", ""), ("Africa", "")],
                Which::Anno117 => &[("Roman", ""), ("Celtic", ""), ("Egyptian", "/egypt/")],
            };
            for (region, word) in regions {
                let began = std::time::Instant::now();
                let own = Land::of(&game, region, 40.0, |own| !word.is_empty() && own.contains(word));
                let own = own.unwrap_or_else(|why| panic!("{region}: {why}"));
                println!("{region}: {} at {:?}, {} pages, plants {:?}, {:?}", own.island, own.start, own.pages.len(), own.plants, began.elapsed());
                for paint in &own.paints {
                    println!("  {paint:?}");
                }
                assert!(!own.paints.is_empty() && !own.pages.is_empty());
                assert!(own.paints.iter().all(|own| own.diffuse.is_some()));
                // The shares of a texel are those of a whole.
                let numbers: std::collections::BTreeSet<u8> = (0..32).collect();
                let at = own.start.map(|at| ((at + own.wide / 2.0) / own.texel) as i64);
                let sum: f64 = numbers.iter().map(|&one| own.share(one, at[0], at[1])).sum();
                println!("  shares there: {sum:.3}");
            }
        }
    }
}
