//! An installed game: its archives are opened once, and then give the files by name.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use crate::archive::{self, Archive, Live, Told, Unread};
use crate::emitter::Unsaid;
use crate::health_117::{self, Healthy};
use crate::lamps;
use crate::logo_1800;
use crate::lone::Users;
use crate::mark_colors::{self, MarkColors};
use crate::mesh_levels;
use crate::mods::{self, Mod};
use crate::mods_on;
use crate::owner_color;
use crate::patch::{changed, order};
use crate::phases::Phases;
use crate::placed::{self, Placed};
use crate::rdp;
use crate::ruins::{self, Ruin};
use crate::shaders::Shaders;
use crate::slots::Slots;
use crate::turning::Rules;
use crate::variants::Variants;

/// The program of the game in *folder*.
pub(crate) fn exe_of(folder: &Path, which: Which) -> PathBuf {
    let name = match which {
        Which::Anno117 => "Anno117.exe",
        Which::Anno1800 => "Anno1800.exe",
    };
    folder.join("Bin/Win64").join(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Anno117,
    Anno1800,
}

pub(crate) const PICTURES: [&str; 9] =
    ["psd", "tga", "png", "dds", "bmp", "jpg", "jpeg", "tif", "tiff"];

type Open = Vec<Weak<Game>>;
/// The games that somebody has open, each once.
static OPEN: Mutex<Open> = Mutex::new(Vec::new());

pub struct Game {
    pub which: Which,
    pub folder: PathBuf,
    archives: Vec<Archive>,
    unread: Vec<Unread>,
    /// What is laid over it, and what was asked for: `mods::wants`.
    mods: Vec<Mod>,
    wanted: Vec<PathBuf>,
    /// What of them cannot be done.
    undone: Vec<String>,
    /// For each file, in lower case, the archive and the entry that the game sees.
    files: HashMap<String, (usize, usize)>,
    shaders: OnceLock<Shaders>,
    unsaid: OnceLock<Unsaid>,
    unsaid_of_lamps: OnceLock<Option<lamps::Unsaid>>,
    variants: OnceLock<Variants>,
    slots: OnceLock<Slots>,
    turning: OnceLock<Result<Rules, String>>,
    users: OnceLock<Users>,
    owner: OnceLock<Result<[f64; 3], String>>,
    phases: OnceLock<Result<Phases, String>>,
    ruins: OnceLock<Result<HashMap<String, Ruin>, String>>,
    ruin_dims: OnceLock<Result<f64, String>>,
    placed: OnceLock<Result<Placed, String>>,
    healthy: OnceLock<Result<Healthy, String>>,
    logo: OnceLock<Result<String, String>>,
    marks: OnceLock<Result<MarkColors, String>>,
    effects: OnceLock<Result<rdp::Units, String>>,
    /// What `pick` found, because the parts of a building name the same files.
    picked: Mutex<HashMap<String, Option<String>>>,
    /// What `together` gave, as long as somebody has it.
    held: Mutex<HashMap<String, Weak<Vec<u8>>>>,
}

impl Game {
    /// Another order of the archives, by their numbers: of a file that several have, the last one counts.
    pub fn rearrange(&mut self, order: &[usize]) {
        let mut own: Vec<Option<Archive>> =
            std::mem::take(&mut self.archives).into_iter().map(Some).collect();
        self.archives = order.iter().filter_map(|&at| own.get_mut(at)?.take()).collect();
        self.archives.extend(own.into_iter().flatten());
        self.files = archive::table(&self.archives);
        self.picked = Mutex::default();
    }

    /// Whether *found* by `pick` is what the game makes of that very name, and no stand-in for it.
    pub fn is_sure(&self, target: &str, found: &str) -> bool {
        self.shipped(target).as_deref() == Some(found)
    }

    /// The names that `pick` was asked for and did not find as such, with what it took in place of each.
    pub fn stand_ins(&self) -> Vec<(String, String)> {
        let picked = self.picked.lock().map(|own| own.clone()).unwrap_or_default();
        let named = picked.into_iter().filter_map(|(target, found)| Some((target, found?)));
        let mut own: Vec<_> =
            named.filter(|(target, found)| !self.is_sure(target, found)).collect();
        own.sort();
        own
    }

    /// The game in *folder*, the same one for all as long as somebody has it open: the lists of its
    /// archives alone are 290 MB in Anno 1800 and 210 MB in Anno 117.
    pub fn shared(folder: &Path) -> Result<Arc<Self>, String> {
        // Whoever comes while it is opened waits for it.
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = mods::wanted(folder);
        let is_it = |own: &Arc<Self>| own.folder == folder && own.wanted == wanted;
        let known = open.iter().filter_map(Weak::upgrade).find(is_it);
        known.map_or_else(|| Self::for_all(&mut open, folder, &|_, _| ()), Ok)
    }

    /// The game in *folder* as it is on the disk now; from now on `shared` gives this one, also
    /// while somebody still has the one before.
    pub fn anew(folder: &Path) -> Result<Arc<Self>, String> {
        Self::anew_told(folder, &|_, _| ())
    }

    /// The same; *told* hears how many of its archives are read: `archive::opens`.
    pub fn anew_told(folder: &Path, told: &Told) -> Result<Arc<Self>, String> {
        Self::for_all(&mut OPEN.lock().unwrap_or_else(PoisonError::into_inner), folder, told)
    }

    fn for_all(open: &mut Open, folder: &Path, told: &Told) -> Result<Arc<Self>, String> {
        let own = Arc::new(Self::opens(folder, told, mods::wanted(folder))?);
        open.retain(|known| known.upgrade().is_some_and(|known| known.folder != folder));
        open.push(Arc::downgrade(&own));
        Ok(own)
    }

    /// Open the game that is installed in *folder*, as it is.
    pub fn open(folder: &Path) -> Result<Self, String> {
        Self::opens(folder, &|_, _| (), Vec::new())
    }

    /// The same with these mods over it, in the game's own order: folders, or single .cfg files.
    pub fn open_with(folder: &Path, mods: &[PathBuf]) -> Result<Self, String> {
        Self::opens(folder, &|_, _| (), mods.into())
    }

    fn opens(folder: &Path, told: &Told, wanted: Vec<PathBuf>) -> Result<Self, String> {
        let data = folder.join("maindata");
        let which = crate::which::which(folder)
            .ok_or_else(|| format!("{}: neither Anno 117 nor Anno 1800", folder.display()))?;
        // First, as a wrong path is told at once.
        let (mods, mut undone) = order::ordered(which, mods::read(&wanted)?);
        let (mut archives, unread) = archive::opens(&data, told)?;
        archives.extend(mods.iter().map(Mod::archive));
        let mut files = archive::table(&archives);
        let chosen = if mods.is_empty() { Ok(Vec::new()) } else { mods_on::options(folder, which) };
        let chosen = chosen.unwrap_or_else(|why| {
            undone.push(why);
            Vec::new()
        });
        let (changed, problems) = changed::archive(which, &mods, &archives, &files, chosen);
        undone.extend(problems);
        if let Some(own) = changed {
            let places = own.entries.iter().enumerate();
            files.extend(places.map(|(at, own)| (own.name.clone(), (archives.len(), at))));
            archives.push(own);
        }
        if which == Which::Anno1800 {
            undone.extend(mods::links(&mods));
        }
        Ok(Self {
            which,
            folder: folder.into(),
            archives,
            unread,
            mods,
            wanted,
            undone,
            files,
            shaders: OnceLock::new(),
            unsaid: OnceLock::new(),
            unsaid_of_lamps: OnceLock::new(),
            variants: OnceLock::new(),
            slots: OnceLock::new(),
            turning: OnceLock::new(),
            users: OnceLock::new(),
            owner: OnceLock::new(),
            phases: OnceLock::new(),
            ruins: OnceLock::new(),
            ruin_dims: OnceLock::new(),
            placed: OnceLock::new(),
            healthy: OnceLock::new(),
            logo: OnceLock::new(),
            marks: OnceLock::new(),
            effects: OnceLock::new(),
            picked: Mutex::default(),
            held: Mutex::default(),
        })
    }

    pub fn exe(&self) -> PathBuf {
        exe_of(&self.folder, self.which)
    }

    pub fn archives(&self) -> &[Archive] {
        &self.archives
    }

    /// All files in lower case, in no order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// The names of the archives, as they lie in the folder of the game.
    pub fn archive_names(&self) -> impl Iterator<Item = &str> {
        self.archives.iter().map(|own| own.name.as_str())
    }

    /// The mods that lie over the game, in their order.
    pub fn mods(&self) -> &[Mod] {
        &self.mods
    }

    /// What of the mods the game would leave out, or cannot be done here.
    pub fn undone(&self) -> &[String] {
        &self.undone
    }

    /// Whether a mod brings a file, in lower case, or changes it.
    pub fn is_modded(&self, name: &str) -> bool {
        self.live(name).is_some_and(|own| !own.archive.loose.is_empty())
    }

    /// The archives that are damaged: the game goes without them.
    pub fn unread(&self) -> &[Unread] {
        &self.unread
    }

    /// The archive that a file, in lower case, comes from.
    pub fn archive_of(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(|own| self.archives[own.0].name.as_str())
    }

    /// How many bytes a file, in lower case, has when it is unpacked.
    pub fn size(&self, name: &str) -> Option<u64> {
        self.live(name).map(|own| own.entry.size)
    }

    pub fn has(&self, name: &str) -> bool {
        self.files.contains_key(name)
    }

    fn live(&self, name: &str) -> Option<Live<'_>> {
        let &(archive, entry) = self.files.get(name)?;
        let archive = &self.archives[archive];
        Some(Live { archive, entry: &archive.entries[entry] })
    }

    /// The bytes of a file, whatever the case of its name.
    pub fn bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        let own =
            self.live(&name.to_lowercase()).ok_or_else(|| format!("the game has no {name}"))?;
        archive::bytes(&own)
    }

    /// The bytes of a large file that several read at the same time: one reads it and the others wait. It is let
    /// go with the last of them.
    pub fn together(&self, name: &str) -> Result<Arc<Vec<u8>>, String> {
        // A reader that broke while it held this is no reason to refuse all that come after it.
        let mut held = self.held.lock().unwrap_or_else(|own| own.into_inner());
        if let Some(own) = held.get(name).and_then(Weak::upgrade) {
            return Ok(own);
        }
        let own = Arc::new(self.bytes(name)?);
        held.insert(name.into(), Arc::downgrade(&own));
        Ok(own)
    }

    /// Every file whose name in lower case is *wanted*, with its bytes. All cores read.
    pub fn all(&self, wanted: impl Fn(&str) -> bool) -> Vec<(String, Result<Vec<u8>, String>)> {
        self.made(self.names().filter(|name| wanted(name)), archive::kept)
    }

    /// The same for files that are known by *name*, each once and in lower case: the others are not
    /// looked through. What the game does not have is left out.
    pub fn named<'a>(
        &self,
        names: impl Iterator<Item = &'a String>,
    ) -> Vec<(String, Result<Vec<u8>, String>)> {
        self.made(names.map(String::as_str), archive::kept)
    }

    /// As `all`, with what *work* makes of the name and the bytes of each, which all cores do too.
    pub fn each<T: Send>(
        &self,
        wanted: impl Fn(&str) -> bool,
        work: impl Fn(&str, &[u8]) -> T + Sync,
    ) -> Vec<(String, Result<T, String>)> {
        let work = |own: &Live, bytes: &[u8]| work(&own.entry.name, bytes);
        self.made(self.names().filter(|name| wanted(name)), |files| {
            archive::with_bytes(files, work)
        })
    }

    /// The same for files that are known by *name*, each once and in lower case.
    pub fn each_named<'a, T: Send>(
        &self,
        names: impl Iterator<Item = &'a String>,
        work: impl Fn(&str, &[u8]) -> T + Sync,
    ) -> Vec<(String, Result<T, String>)> {
        let work = |own: &Live, bytes: &[u8]| work(&own.entry.name, bytes);
        self.made(names.map(String::as_str), |files| archive::with_bytes(files, work))
    }

    /// What *reads* gives for the files with these *names*, in the order in which they lie.
    fn made<'a, T>(
        &self,
        names: impl Iterator<Item = &'a str>,
        reads: impl Fn(&[Live]) -> Vec<Result<T, String>>,
    ) -> Vec<(String, Result<T, String>)> {
        let mut found: Vec<(&str, Live)> =
            names.filter_map(|name| Some((name, self.live(name)?))).collect();
        found.sort_by(|(_, one), (_, other)| one.place().cmp(&other.place()));
        let (names, files): (Vec<&str>, Vec<Live>) = found.into_iter().unzip();
        names.into_iter().map(str::to_string).zip(reads(&files)).collect()
    }

    /// What the exe says of particle effects; read when it is first asked for.
    pub fn unsaid(&self) -> &Unsaid {
        self.unsaid.get_or_init(|| Unsaid::read(self))
    }

    /// Anno 117: the bits of the variant that the object *cfg* shows. The first question reads assets.xml; when that
    /// fails no part of a variant is seen.
    pub fn variant_of(&self, cfg: &str) -> u32 {
        self.variants.get_or_init(|| Variants::read(self).unwrap_or_default()).of_object(cfg)
    }

    /// Anno 1800: whether the building *cfg* stands on a slot of the island. The first question reads assets.xml; when
    /// that fails none does.
    pub fn is_on_slot(&self, cfg: &str) -> bool {
        self.slots.get_or_init(|| Slots::read(self).unwrap_or_default()).has(cfg)
    }

    /// The colour that `Dye::Owner` takes, as the shaders multiply with it. Err: NOT FOUND.
    pub fn owner_color(&self) -> Result<[f64; 3], &str> {
        let own = self.owner.get_or_init(|| owner_color::read(self));
        own.as_ref().copied().map_err(|why| &why[..])
    }

    /// Anno 117: the phases of its volcanoes, with the ambient and the lava of each. Err: NOT FOUND.
    pub fn phases(&self) -> Result<&Phases, &str> {
        self.phases.get_or_init(|| Phases::read(self)).as_ref().map_err(|why| &why[..])
    }

    /// What each building is like as a ruin, by its .cfg. Err: not readable.
    pub fn ruins(&self) -> Result<&HashMap<String, Ruin>, &str> {
        self.ruins.get_or_init(|| ruins::read(self)).as_ref().map_err(|why| &why[..])
    }

    /// Anno 1800: what the colour of the decals of a ruin is taken times. Err: NOT FOUND.
    pub fn ruin_dims(&self) -> Result<f64, &str> {
        self.ruin_dims.get_or_init(|| ruins::dims(self)).as_ref().copied().map_err(|why| &why[..])
    }

    /// The bits that an object has up as it stands on an island.
    pub fn placed(&self) -> Result<Placed, &str> {
        self.placed.get_or_init(|| placed::read(self)).as_ref().copied().map_err(|why| &why[..])
    }

    /// How the marks on the ground get the colour of their object. Err: NOT FOUND.
    pub fn mark_colors(&self) -> Result<MarkColors, &str> {
        let own = self.marks.get_or_init(|| mark_colors::read(self));
        own.as_ref().copied().map_err(|why| &why[..])
    }

    /// What the numbers of a particle effect are worth. Err: NOT FOUND.
    pub fn effect_units(&self) -> Result<rdp::Units, String> {
        self.effects.get_or_init(|| rdp::Units::read(self)).clone()
    }

    /// Anno 1800: the picture of the logo of who owns nothing yet. Err: NOT FOUND.
    pub(crate) fn logo(&self) -> Result<&str, &str> {
        let own = self.logo.get_or_init(|| logo_1800::read(self));
        own.as_ref().map(|own| &own[..]).map_err(|why| &why[..])
    }

    /// Anno 117: which bit a building has up while it is whole. Err: NOT FOUND.
    pub(crate) fn healthy(&self) -> Result<&Healthy, &str> {
        self.healthy.get_or_init(|| health_117::read(self)).as_ref().map_err(|why| &why[..])
    }

    /// How the parts with `Part::turns` move. Err: NOT FOUND, they stand still.
    pub fn turning(&self) -> Result<&Rules, &str> {
        self.turning.get_or_init(|| Rules::read(self)).as_ref().map_err(|why| &why[..])
    }

    /// Which files name a mesh or a texture. The first question reads every .cfg and .prp.
    pub(crate) fn users(&self) -> &Users {
        self.users.get_or_init(|| Users::read(self))
    }

    /// What the exe says of lamps; None: NOT FOUND.
    pub fn unsaid_of_lamps(&self) -> Option<&lamps::Unsaid> {
        self.unsaid_of_lamps.get_or_init(|| lamps::Unsaid::read(self)).as_ref()
    }

    /// What the exe and the shaders of the game say; read when it is first asked for.
    pub fn shaders(&self) -> &Shaders {
        self.shaders.get_or_init(|| Shaders::read(self))
    }

    /// The shipped file for a path that a .cfg names (`cfg::resolved`): the files name what the artists worked on,
    /// so `wall_diff.psd` is `wall_diff_0.dds`. None where only a guess by a like name would be left.
    pub fn pick(&self, target: &str) -> Option<String> {
        let known = |own: &Self| own.picked.lock().map_or(None, |own| own.get(target).cloned());
        if let Some(found) = known(self) {
            return found;
        }
        let found = self.look_for(target);
        if let Ok(mut picked) = self.picked.lock() {
            picked.insert(target.into(), found.clone());
        }
        found
    }

    /// What each step answers, counted over all files of both games, and which of them the games do themselves:
    /// docs/shared/engine/game-data-scan.md, "What our search for a named file answers".
    fn look_for(&self, target: &str) -> Option<String> {
        let is_mesh = target.ends_with(".rdm") || target.ends_with(".fbx");
        let coarser = || mesh_levels::finest(self, target).filter(|_| is_mesh).map(|own| own.0);
        self.shipped(target).or_else(|| self.without_spaces(target)).or_else(coarser)
    }

    /// The shipped file of that name, or the one that the game takes for it.
    pub(crate) fn shipped(&self, target: &str) -> Option<String> {
        let (stem, ending) = target.rsplit_once('.').unwrap_or((target, ""));
        let is_117 = self.which == Which::Anno117;
        let made = match ending {
            // Its finest level; the name as it is comes after that. Anno 1800: 0x141ec11f0, 0x141ebd3c5, 0x141ec17ac.
            // Anno 117: 0x1426040d3, 0x142604190. That game makes the name in protected code (0x142607f30), and what
            // opens the file is protected too (0x1403ded60): whether it changes a name once more is UNKNOWN.
            own if PICTURES.contains(&own) => Some(format!("{stem}_0.dds")),
            "fbx" if is_117 => Some(format!("{stem}.rdm")), // 0x1423172e0, 0x14ab41de0
            _ => None,
        };
        // Some files of Anno 117 are only there as the copy that it loads (`loaded_cfg`).
        let copied = target.strip_prefix("data/").filter(|_| is_117 && ending == "cfg");
        let copy = copied.map(|rest| format!("shared/{rest}"));
        made.into_iter().chain([target.to_owned()]).chain(copy).find(|name| self.has(name))
    }

    /// INFERRED, Anno 117 only: a space in the name of a picture is a line under it, or nothing beside one. Seven
    /// pictures of two objects are shipped like that (a statue, asset 182477, and a building site), and no other
    /// file names those of the statue. The place that would tell is the protected code of `shipped`.
    fn without_spaces(&self, target: &str) -> Option<String> {
        let ending = target.rsplit_once('.').map_or("", |own| own.1);
        let (folder, name) = target.rsplit_once('/').filter(|own| own.1.contains(' '))?;
        let parts: Vec<&str> = name.split('_').map(str::trim).collect();
        let name = parts.join("_").replace(' ', "_");
        (self.which == Which::Anno117 && PICTURES.contains(&ending))
            .then(|| self.shipped(&format!("{folder}/{name}")))
            .flatten()
    }

    /// Anno 117 loads the copy of a .cfg under shared/ in place of that under data/. INFERRED: not where a mod
    /// brings the one under data/, which nobody would see then (none of the mods here does; job 154).
    pub fn loaded_cfg(&self, name: &str) -> String {
        let shared = name.strip_prefix("data/").map(|rest| format!("shared/{rest}"));
        shared
            .filter(|path| self.which == Which::Anno117 && self.has(path))
            .filter(|path| !self.is_modded(name) || self.is_modded(path))
            .unwrap_or_else(|| name.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the games"]
    fn a_game_is_open_once_and_goes_with_the_last_who_has_it() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let shared = || Game::shared(folder.as_ref()).unwrap();
            let (one, other) = (shared(), shared());
            assert!(Arc::ptr_eq(&one, &other));
            let known = Arc::downgrade(&one);
            drop(one);
            assert!(known.upgrade().is_some());
            // Read again while somebody still has the old one.
            let new = Game::anew(folder.as_ref()).unwrap();
            assert!(!Arc::ptr_eq(&new, &other) && Arc::ptr_eq(&new, &shared()));
            drop(other);
            assert!(known.upgrade().is_none());
        }
        assert!(Game::shared("no such folder".as_ref()).is_err());
    }

    /// Read from the installed game; without it there is nothing to compare.
    fn game(name: &str) -> Option<Game> {
        let steam = "C:/Program Files (x86)/Steam/steamapps/common/";
        Game::open(&Path::new(steam).join(name)).ok()
    }

    #[test]
    fn a_name_of_anno_117_is_its_own_file_or_none() {
        let Some(game) = game("Anno 117 - Pax Romana") else { return };
        let of = |name: &str| game.pick(&format!("data/base/graphics/{name}"));
        let is = |name: &str| Some(format!("data/base/graphics/{name}"));
        let floor = "roman/buildings/public/forum/maps/mosaic_v2_diff";
        assert_eq!(of(&format!("{floor}.tga")), is(&format!("{floor}_0.dds")));
        assert_eq!(of(&format!("{floor}_0.dds")), is(&format!("{floor}_0.dds")));
        let ground = "library/systems/polygon_base/rdm/ground_xxxx";
        assert_eq!(of(&format!("{ground}.fbx")), is(&format!("{ground}.rdm")));
        // Only its copy is shipped.
        let hanging = "library/props/decoration/cloth/cloth_hanging_06.cfg";
        assert_eq!(of(hanging), Some(format!("shared/base/graphics/{hanging}")));
        // Another people has it, and the ship without the skin.
        assert_eq!(
            of("roman_celtic/buildings/public/forum/maps/public_roman_forum_wall_diff.tga"),
            None
        );
        let ship = "roman/units/ships/flagship_01/maps/flagship_01_back_module_dye.psd";
        assert!(of(ship).is_some());
        assert_eq!(of(&format!("skins/skin_05_white/{ship}")), None);
        // INFERRED: told as a stand-in.
        let statues = "data/dlc03/graphics/egypt/buildings/ornaments/hall_of_fame/statues/maps/";
        let statue = format!("{statues}egypt_material _49_statue_06_diff.tga");
        let found = game.pick(&statue).unwrap();
        assert_eq!(found, format!("{statues}egypt_material_49_statue_06_diff_0.dds"));
        assert!(!game.is_sure(&statue, &found));
    }

    /// Five models of shipped files: no folder is added to a name, and without `_lod0` in it the game begins with
    /// `_lod1` where the name itself is not shipped (0x14ae67bc0, 0x14aff67e0).
    #[test]
    fn a_model_of_anno_117_has_no_other_name() {
        let Some(game) = game("Anno 117 - Pax Romana") else { return };
        let wild = "data/base/graphics/library/wildlife";
        for (name, inside) in [
            ("donkey/donkey_01", "donkey/rdm/donkey_01"),
            ("oxen/oxen_base_01", "oxen/rdm/oxen_base_01"),
            ("oxen/oxen_base_02", "oxen/rdm/oxen_base_02"),
        ] {
            assert!(game.has(&format!("{wild}/{inside}_lod0.rdm")), "{inside}");
            assert_eq!(game.pick(&format!("{wild}/{name}.rdm")), None, "{name}");
        }
        let army = "data/base/graphics/celtic/units/army/chariot_01/rdm/chariot_rig_01";
        for own in [army.to_owned(), format!("{wild}/elephant/rdm/elephant_african_01")] {
            assert!(game.has(&format!("{own}_lod0.rdm")), "{own}");
            assert_eq!(game.pick(&format!("{own}.rdm")), Some(format!("{own}_lod1.rdm")));
        }
    }

    #[test]
    fn a_name_of_anno_1800_is_its_first_level_or_itself() {
        let Some(game) = game("Anno 1800") else { return };
        let noise = "data/graphics/effects/noise/perlin_noise.dds";
        assert_eq!(game.pick(noise).as_deref(), Some(noise));
        let horse = "data/graphics/vehicle/horse_drawn_carriage_01/maps/cargo_carriage_horse_diff";
        let found = game.pick(&format!("{horse}.psd"));
        assert_eq!(found, Some(format!("{horse}_0.dds")));
        assert!(game.is_sure(&format!("{horse}.psd"), &found.unwrap()));
        let pond =
            "data/cdlc12/graphics/buildings/ornamental/lake_system/maps/pond_system_metal_001";
        assert_eq!(game.pick(&format!("{pond}.psd")), None);
        // Without a level the game tries _lod1 to _lod4 and never _lod0, which is shipped too (0x141e7ec80).
        let barrel = "data/graphics/props/storage/rdm/barrel_01";
        assert!(game.has(&format!("{barrel}_lod0.rdm")));
        assert_eq!(game.pick(&format!("{barrel}.rdm")), Some(format!("{barrel}_lod1.rdm")));
        // Nor a folder that the name leaves out.
        assert_eq!(game.pick("data/graphics/props/storage/barrel_01.rdm"), None);
    }
}
