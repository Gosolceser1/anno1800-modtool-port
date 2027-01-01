//! What `style` measured of a mod, in words for its author: what will not work, what stands out
//! beside the game's own buildings, and what fits. Each line says the number of the mod, that of
//! the game, and what to do.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::catalogue::{Catalogue, sources};
use crate::game::Game;
use crate::mod_check::Checked;
use crate::neighbours::{Near, Town};
use crate::people::unmet;
use crate::regions::Regions;
use crate::style::{Compared, NONE, Odd, Sheet, Sheets, compared};
use crate::style_kept;
use crate::style_looks::{self, Looks, MEASURES, Painted, TOLD, Unpack};
use crate::style_marks::{JudgedBy, Marks};
use crate::style_shape::{self, Among, CLEAR, PLAIN, REACH, SEEN, SHARP, Shape, Shaped, Shapes};

/// With so many of the game's buildings, of any kind, one is compared: the nearest. Our own choice.
const COMPARED: usize = 120;
/// A rule by which more than so many of a hundred of the game's own stand out says nothing: what it
/// finds is told and not blamed. Our own choice.
const WEAK: usize = 10;
/// The form is compared with those of its kind where there are so many. Our own.
const FORMS: usize = 40;
/// So many files are named in one line.
const NAMED: usize = 3;
/// One material of so many may name no picture: that is a plain colour. Our own choice.
const FEW: usize = 10;

/// One object of a mod.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub cfg: String,
    /// With what it was compared, and what was not.
    pub about: Vec<String>,
    pub broken: Vec<String>,
    pub stands_out: Vec<String>,
    pub fits: Vec<String>,
    /// All .cfg files of the object.
    pub files: BTreeSet<String>,
    /// Of its pictures, set where the words are chosen: the viewer shows them as colours.
    pub marks: Marks,
}

impl Report {
    /// As text, the three groups in their order.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.cfg.clone()];
        lines.extend(self.about.iter().map(|own| format!("    {own}")));
        let groups = [
            ("WILL NOT WORK", &self.broken),
            ("STANDS OUT", &self.stands_out),
            ("FITS", &self.fits),
        ];
        for (title, all) in groups {
            let count = if all.is_empty() { "nothing".into() } else { all.len().to_string() };
            lines.push(format!("  {title}: {count}"));
            lines.extend(all.iter().map(|own| format!("    {own}")));
        }
        lines
    }
}

fn named(all: &[String]) -> String {
    let last = |own: &String| own.rsplit('/').next().unwrap_or(own).to_owned();
    let first: Vec<String> = all.iter().take(NAMED).map(last).collect();
    let more = all.len().saturating_sub(NAMED);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    first.join(", ") + &more
}

/// What an author can do about it.
fn advice(own: &Odd) -> String {
    let what = own.what.as_str();
    let usual = &own.usual;
    if what.starts_with("the shader") {
        "Take a ShaderID that a material of the game has.".into()
    } else if what.starts_with("format of") {
        format!("Save the picture as {usual}, as the game does.")
    } else if what.starts_with("sizes of") {
        "Save the picture with all its smaller sizes (mipmaps); without them it flickers from afar."
            .into()
    } else if what.starts_with("vertices of") {
        format!("Export the mesh with what the game's have: {usual}.")
    } else if what.starts_with("detail of") && own.value.starts_with("one") {
        "Add simpler meshes for afar, as the game names them: _lod1, _lod2 and so on.".into()
    } else {
        format!("The game's usually: {usual}.")
    }
}

fn line(own: &Odd) -> String {
    let [count, all] = own.count;
    format!("{}: {} ({count} of {all})", own.what, own.value)
}

/// What only few of the game's have, and what is no fault.
fn is_harmless(own: &Odd) -> bool {
    let [count, all] = own.count;
    own.what.starts_with("detail of") && !own.value.starts_with("one")
        || own.value == NONE && count * FEW <= all
}

/// The *own* numbers in words.
fn sorted(own: &Compared, mut report: Report) -> Report {
    for one in &own.odd {
        let (what, of) = (line(one), one.of);
        if one.value.starts_with("unknown") {
            let files = named(&one.files);
            report.broken.push(format!("{what}: in {files}. {}", advice(one)));
        } else if !is_harmless(one)
            && (one.is_nowhere()
            // Simpler meshes for afar do no harm, and one material of many may do without a picture.
            // The games have many ways to pack a corner, and rare ones do no harm.
            || one.is_rare() && !one.what.starts_with("vertices of") && one.alarms * 100 <= of * WEAK)
        {
            let much = if one.is_nowhere() {
                format!("none of {of} buildings of the game has it")
            } else {
                format!("only {} of {of} buildings of the game have as much of it", one.as_much)
            };
            report.stands_out.push(format!(
                "{what}: {much}. {} In {}. {}",
                advice(one),
                named(&one.files),
                too(one.alarms, of)
            ));
        } else if one.of > one.as_much || one.value != one.usual {
            report.fits.push(format!("{what}: {} of {of} buildings as much", one.as_much));
        } else {
            report.fits.push(format!("{what}: as all {of} buildings of the game"));
        }
    }
    if !own.has_ground {
        report.about.push(
            "it takes no ground, as people, vehicles and props do. If it is a building: add an \
             .ifo file with the tiles that it takes (BuildBlocker)"
                .into(),
        );
        return report;
    }
    // What too many of the game's own lack is told, too, and blames nobody.
    let mut lacks = |what: String, count: usize, advice: &str| {
        let lack = own.kind - count;
        let says = format!("{what}: {count} of {} buildings of its kind do", own.kind);
        if lack * 100 > own.kind * WEAK {
            report.fits.push(says);
        } else {
            report.stands_out.push(format!("{says}. {advice} {}", too(lack, own.kind)));
        }
    };
    for (state, count) in &own.states {
        let what = format!("it plays nothing for sequence {state}");
        lacks(what, *count, "Add a SEQUENCE with this SequenceID.");
    }
    if !own.glows && own.glowing * 2 > own.kind {
        let advice = "Give a material NIGHT_GLOW_ENABLED and a cNightGlowMap.";
        lacks("nothing of it glows at night".into(), own.glowing, advice);
    }
    report
}

/// The pictures of a mod in words.
fn painted(all: &[Painted], shares: &BTreeMap<String, f64>, report: &mut Report) {
    /// What to do with too little and with too much of each of `MEASURES`.
    const ADVICE: [[&str; 2]; 6] = [
        ["Make it brighter", "Make it darker"],
        ["Give it more contrast", "Give it less contrast"],
        ["Give it stronger colours", "Give it weaker colours"],
        [
            "Make it shinier: a brighter alpha of the normal map",
            "Make it duller: a darker alpha of the normal map",
        ],
        ["", ""], // `TOLD`
        ["Make its normal map stronger", "Make its normal map weaker"],
    ];
    /// The one of them where a number of the material can do it, too.
    const SHINE: usize = 3;
    const BRIGHTNESS: usize = 0;
    // Two shaders can use one picture: what both say of it is said once.
    let mut said = BTreeSet::new();
    for own in all {
        let (file, is_seen) = covers(&own.file, shares);
        let mut fits = Vec::new();
        for (at, one) in own.measures.iter().enumerate() {
            let (name, advice) = (MEASURES[at], ADVICE[at]);
            let Some(one) = one else { continue };
            let [least, middle, most] = one.kin;
            let is_weak = at == TOLD || one.alarms * 100 > own.of * WEAK;
            let is_more = one.is_more().filter(|_| !is_weak && is_seen);
            if at == BRIGHTNESS {
                report.marks.sets(&own.file, JudgedBy::Brightness, is_more);
            }
            let Some(is_more) = is_more else {
                fits.push(format!("{name} {:.0} (theirs {least:.0} to {most:.0})", one.own));
                continue;
            };
            if !said.insert((&own.file, at, is_more)) {
                continue;
            }
            let or = if own.scales_gloss && at == SHINE {
                ", or another cGlossinessFactor in its material"
            } else {
                ""
            };
            report.stands_out.push(format!(
                "{file}: {name} {:.1}, theirs {least:.1} to {most:.1}, the middle {middle:.1}. {}{or}. \
                 The nearest of the game, to use or to compare: {}. ({} of {} pictures of the \
                 game's own get this too.)",
                one.own,
                advice[usize::from(is_more)],
                own.nearest,
                one.alarms,
                own.of
            ));
        }
        if !fits.is_empty() {
            let fits = fits.join(", ");
            report.fits.push(format!("{file}: {fits}; most like it in the game: {}", own.nearest));
        }
    }
}

/// How the games themselves sort their buildings: production, public, residence and so on.
fn folder_of(cfg: &str) -> Option<&str> {
    cfg.split_once("/buildings/")?.1.split_once('/').map(|own| own.0)
}

/// A picture with how much of the object it covers, and whether that is seen. One that no mesh has as the
/// object stands lies on the ground, or belongs to another state of it: that is taken for seen.
fn covers(file: &String, shares: &BTreeMap<String, f64>) -> (String, bool) {
    let name = named(std::slice::from_ref(file));
    match shares.get(file) {
        None => (name, true),
        Some(own) if *own < SEEN => {
            (format!("{name}, on {:.1} % of its surface, which is hardly seen", own * 100.0), false)
        }
        Some(own) => (format!("{name}, on {:.0} % of its surface", own * 100.0), true),
    }
}

/// The form of a mod in words.
fn shaped(own: &Shaped, shares: &BTreeMap<String, f64>, report: &mut Report) {
    let round = |own: f64| if own < 10.0 { format!("{own:.2}") } else { format!("{own:.0}") };
    let mut tells =
        |what: &str, one: &Among, is_more: Option<bool>, (advice, same): ([&str; 2], usize)| {
            let [least, middle, most] = one.usual.map(round);
            let says = format!("{what}: {} (usual {least} to {most})", round(one.own));
            // Beyond what is usual, and not by so much that it stands out.
            let is_near = is_more.is_none() && one.is_more([1.0; 2]).is_some();
            match is_more {
                None if is_near => {
                    report.fits.push(format!("{says}: beyond what is usual, and no fault"))
                }
                None => report.fits.push(says),
                // What does no harm has no advice.
                Some(is_more) if advice[usize::from(is_more)].is_empty() => {
                    report.fits.push(format!("{says}: that does no harm"));
                }
                Some(is_more) => report.stands_out.push(format!(
                    "{says}, {} than {} of {} of the game's, the middle is {middle}. {}. {}",
                    if is_more { "more" } else { "less" },
                    if is_more { one.less } else { one.more },
                    one.of,
                    advice[usize::from(is_more)],
                    too(same, one.of)
                )),
            }
        };
    for (at, one) in &own.measures {
        let (what, advice) = style_shape::MEASURES[*at];
        let is_small = *at == REACH.0 && one.own < REACH.1;
        let from = if *at == REACH.0 { REACH.1 } else { 0.0 };
        let same = one.alike([CLEAR; 2], from);
        tells(what, one, one.is_more([CLEAR; 2]).filter(|_| !is_small), (advice, same));
    }
    let mut marks = Marks::default();
    for (file, one) in &own.pixels {
        let (name, is_seen) = covers(file, shares);
        let what = format!("{name}: pixels on a tile of surface");
        // Such a picture gives only its colour: no pattern of it could look blurred.
        let is_more = one.is_more(SHARP).filter(|_| is_seen && one.own >= PLAIN);
        marks.sets(file, JudgedBy::Sharpness, is_more);
        tells(
            &what,
            one,
            is_more,
            (
                [
                    "It looks blurred beside the game's: use a larger picture or repeat it more often",
                    "It is sharper than the game's: use a smaller picture or repeat it less often",
                ],
                one.alike(SHARP, PLAIN),
            ),
        );
    }
    report.marks.takes(&marks);
}

/// The places that the people of the object are sent to, and that its .fc does not have.
fn peopled(cfg: &str, game: &Game, (bare, kin): (&Game, &[String]), report: &mut Report) {
    let file = format!("{}.fc", cfg.strip_suffix(".cfg").unwrap_or(cfg));
    if !game.has(&file) || game.is_modded(cfg) && !game.is_modded(&file) {
        return;
    }
    let short = named(std::slice::from_ref(&file));
    match game.bytes(&file).ok().and_then(|own| unmet(&own, game.which)) {
        None => report.broken.push(format!("{short}: it cannot be read, so nobody is there")),
        Some(own) if own.is_empty() => {
            report.fits.push(format!("{short}: all places that its people are sent to are there"));
        }
        Some(own) => {
            // Read only now: most objects need no such count.
            let file = |own: &String| format!("{}.fc", own.strip_suffix(".cfg").unwrap_or(own));
            let read = |own: String| unmet(&bare.bytes(&own).ok()?, bare.which);
            let its: Vec<_> =
                kin.iter().map(file).filter(|own| bare.has(own)).filter_map(read).collect();
            let same = its.iter().filter(|own| !own.is_empty()).count();
            report.stands_out.push(format!(
                "{short}: people are sent to {}, and there is no such place or way in it. Add it \
                 under DummyRoot or SplineData, or take another name. {}",
                own.join(", "),
                too(same, its.len())
            ));
        }
    }
}

/// How many of the game's own get the same remark: by that one can weigh it.
fn too(same: usize, of: usize) -> String {
    format!("({same} of {of} of the game's own get this too.)")
}

/// How a picture is read, and the file for what was measured of the game (`style_kept`).
#[derive(Clone, Copy)]
pub struct With<'a> {
    pub unpack: Unpack<'a>,
    pub kept: Option<&'a Path>,
}

type Kept = (Vec<(String, Sheet)>, Vec<(String, Shape)>, style_looks::Kept);

/// The objects *all* of the mods that lie over *game*, compared with the game's own buildings as they
/// are without any mod. One of the game itself is judged as if a mod had brought it: that shows how far
/// this can be trusted. Then what went wrong with the file of `With`.
pub fn judged(
    game: &Game,
    all: &[String],
    with: With,
) -> Result<(Vec<Report>, Option<String>), String> {
    let catalogue = Catalogue::read(game)?;
    let (regions, _) = Regions::open(game)?;
    let of = |own: i64| regions.of(own).into_iter().map(String::from).collect::<Vec<_>>();
    let bare = Game::open(&game.folder)?;
    let stamps = style_kept::stamps(&bare);
    let stamps = stamps.as_deref();
    let is_other = game.is_modded(sources(game.which).assets);
    let its = if is_other { Some(Catalogue::read(&bare)?) } else { None };
    let town =
        Town::new((game, &catalogue), Some((&bare, its.as_ref().unwrap_or(&catalogue))), &of);
    let kept: Option<Kept> = with.kept.and_then(|own| style_kept::read(own, stamps));
    let kept = kept.unwrap_or_default();
    let mut sheets = [Sheets::new(game, Vec::new()), Sheets::new(&bare, kept.0)];
    let mut shapes = [Shapes::new(game, Vec::new()), Shapes::new(&bare, kept.1)];
    let mut looks = [
        Looks::new(game, with.unpack, style_looks::Kept::default()),
        Looks::new(&bare, with.unpack, kept.2),
    ];
    let [its_sheets, sheets] = &mut sheets;
    let [its_shapes, shapes] = &mut shapes;
    let [its_looks, looks] = &mut looks;
    let count = [sheets.count(), shapes.count(), looks.count()];
    let mut found = Vec::new();
    for cfg in all {
        let is_mods = game.is_modded(cfg);
        let near = |is_kind| town.among(cfg, COMPARED, is_kind);
        let mut report = Report { cfg: cfg.clone(), ..Report::default() };
        let near = near(false).map(|all| (all, near(true).unwrap_or_default()));
        let (all, kind) = match near {
            Ok(own) => own,
            Err(why) => {
                report.about.push(format!("NOT COMPARED: {why}"));
                found.push(report);
                continue;
            }
        };
        let names =
            |own: &[Near]| -> Vec<String> { own.iter().map(|own| own.cfg.clone()).collect() };
        let own = compared(cfg, (&names(&all), &names(&kind)), its_sheets, sheets);
        report.about.push(format!(
            "{} of its {} .cfg files are the mod's own: only these are judged",
            own.own, own.all
        ));
        report.about.push(format!(
            "compared with the {} nearest buildings of the game of its region, {} of its kind",
            own.buildings, own.kind
        ));
        if let Some(first) = kind.first().or(all.first()) {
            report.about.push(format!("the nearest: {}: {}", first.name, first.why));
        }
        let mut report = sorted(&own, report);
        report.files = own.files;
        // The files say what is painted, and what stands there says it of the props, too.
        let mut its = its_sheets.paints(std::slice::from_ref(cfg), is_mods);
        its.extend(its_shapes.paints(std::slice::from_ref(cfg), is_mods));
        let mut games = BTreeSet::new();
        if !its.is_empty() {
            games = sheets.paints(&names(&all), false);
            games.extend(shapes.paints(&names(&all), false));
            // Nothing is compared with itself.
            let known: BTreeSet<&String> = its.iter().map(|own| &own.diffuse).collect();
            // A mod's pictures are only its own. So of a building of the game those count that no
            // other of these has: not the ropes and trees that lie ready for all of them.
            let shared: BTreeSet<String> = (games.iter().map(|own| &own.diffuse))
                .filter(|own| !is_mods && known.contains(own))
                .cloned()
                .collect();
            games.retain(|own| !known.contains(&own.diffuse));
            its.retain(|own| !shared.contains(&own.diffuse));
        }
        let only: BTreeSet<String> = its.iter().map(|own| own.diffuse.clone()).collect();
        let (judged, left_out) = its_looks.judged(&its, &games, looks);
        if !judged.is_empty() {
            report.about.push(
                "each material is compared by its pictures with the 40 of these buildings that \
                 are most like it in hue and pattern, by numbers from 0 to 100"
                    .into(),
            );
        }
        for (file, why) in left_out {
            report.about.push(format!("NOT COMPARED: {}: {why}", named(&[file])));
        }
        let shares = its_shapes.shares(cfg).unwrap_or_default();
        painted(&judged, &shares, &mut report);
        peopled(cfg, game, (&bare, &names(&all)), &mut report);
        // A field is lower than a house: with enough of its own kind it is compared with those.
        // Anno 117 has small kinds: then with those of the same folder, such as buildings/production.
        let nearest = all.first().filter(|_| is_mods).map_or(cfg, |own| &own.cfg);
        let folder = folder_of(nearest);
        let mut alike = all.clone();
        alike.retain(|own| folder.is_some() && folder_of(&own.cfg) == folder);
        let (kin, of) = if kind.len() >= FORMS {
            (&kind, "of its kind".to_owned())
        } else if alike.len() >= FORMS {
            (&alike, format!("of the game's folder {}", folder.unwrap_or_default()))
        } else {
            (&all, "of any kind".to_owned())
        };
        if let Some(own) = its_shapes.judged(cfg, (&names(kin), &only), shapes) {
            report.about.push(format!(
                "its form is measured as it stands, with the pieces of the game on it, and \
                 compared with {} {}: usual is what 90 of 100 of them have",
                kin.len(),
                of
            ));
            shaped(&own, &shares, &mut report);
        }
        // Kept for the objects that follow: they are compared without these, too.
        let failed = [&its_sheets.failed, &its_looks.failed, &its_shapes.failed];
        let failed = failed.into_iter().chain([&sheets.failed, &looks.failed, &shapes.failed]);
        for own in failed.flatten().collect::<BTreeSet<_>>() {
            report.about.push(format!("NOT MEASURED: {own}: this program itself failed at it"));
        }
        found.push(report);
    }
    let is_new = count != [sheets.count(), shapes.count(), looks.count()];
    let unkept = with.kept.filter(|_| is_new).and_then(|own| {
        let all: Kept = (sheets.kept(), shapes.kept(), looks.kept());
        style_kept::write(own, (&bare, stamps), &all).err()
    });
    Ok((found, unkept))
}

/// What to do about a file that is missing, where its name alone does not say it.
fn help(name: &str) -> &'static str {
    let is_grass = name.ends_with(".prp") && name.contains("_decal_detail");
    if is_grass {
        ". No file says this name: the game makes it for a decal with HasDetails, whose grass it is. Add \
         the file, or switch HasDetails off"
    } else {
        ""
    }
}

/// What *checked* found missing in the files of this object.
fn lacks(checked: &Checked, own: &mut Report) {
    let missing =
        checked.missing.iter().filter(|one| one.by.iter().any(|by| own.files.contains(by)));
    let missing = missing.map(|one| format!("{} is nowhere", one.name));
    let models = checked.models.iter().filter(|one| own.files.contains(&one.0));
    let models = models.map(|one| format!("{}: {}", named(std::slice::from_ref(&one.0)), one.1));
    own.broken.extend(missing.chain(models).collect::<BTreeSet<_>>());
}

/// To be called when the program begins: what is kept for the next report belongs to this program, and
/// an update can put another file at its place while it runs.
pub fn begins() {
    let _ = style_kept::program();
}

/// The whole answer: what holds for the mod as one, and then each object.
/// *checked*: what `mod_check` said of the same mods.
pub fn lines(game: &Game, checked: &Checked, with: With) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let missing: BTreeSet<String> = checked
        .missing
        .iter()
        .map(|own| {
            let help = help(&own.name);
            format!("{} is named by {} and is nowhere{help}", own.name, named(&own.by))
        })
        .chain(checked.unmade.iter().map(|own| format!("{} is there, {} is not", own.0, own.1)))
        .chain(checked.models.iter().map(|own| format!("{}: {}", own.0, own.1)))
        .collect();
    if !missing.is_empty() {
        lines.push(format!("WILL NOT WORK, the mod as a whole: {}", missing.len()));
        lines.extend(missing.into_iter().map(|own| format!("    {own}")));
        lines.push(String::new());
    }
    let (all, unkept) = judged(game, &checked.wholes, with)?;
    if let Some(why) = unkept {
        lines.push(format!("The next report will take as long: nothing could be kept. {why}"));
        lines.push(String::new());
    }
    for mut own in all {
        lacks(checked, &mut own);
        lines.extend(own.lines());
        lines.push(String::new());
    }
    lines.push(
        "A few of the games' own buildings have a line under STANDS OUT as well, about one in eight: a \
         single one is a hint and no fault."
            .into(),
    );
    lines.push(
        "Not measured: whether it reads well from the camera of the game, its design itself, and \
         taste. No program can."
            .into(),
    );
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mod_check::Missing;

    fn odd(what: &str, value: &str, has: usize, as_much: usize) -> Odd {
        Odd {
            what: what.into(),
            value: value.into(),
            count: [2, 3],
            files: vec!["data/a/b.dds".into()],
            of: 100,
            has,
            as_much,
            usual: "BC7".into(),
            alarms: 10,
        }
    }

    #[test]
    fn an_object_says_what_its_own_files_lack() {
        let missing = |name: &str, by: &str| Missing {
            name: name.into(),
            by: vec![by.into()],
            game_has: None,
        };
        let checked = Checked {
            missing: vec![
                missing("m/a_decal_detail01.prp", "m/part.cfg"),
                missing("m/x.rdm", "m/b.cfg"),
            ],
            models: vec![("m/a.cfg".into(), "a model: no mesh".into())],
            ..Checked::default()
        };
        let files = ["m/a.cfg", "m/part.cfg"].map(String::from).into();
        let mut own = Report { files, ..Report::default() };
        lacks(&checked, &mut own);
        assert_eq!(own.broken, ["a.cfg: a model: no mesh", "m/a_decal_detail01.prp is nowhere"]);
        assert!(
            help("m/a_decal_detail01.prp").contains("HasDetails") && help("m/x.prp").is_empty()
        );
    }

    #[test]
    fn a_form_is_told_in_words() {
        let all: Vec<f64> = [4.0; 97].into_iter().chain([1000.0, 2000.0]).collect();
        let one = |own| Among {
            own,
            less: 98,
            more: 1,
            of: 99,
            usual: [1.0, 4.0, 12.5],
            all: all.clone(),
        };
        let own = Shaped {
            measures: vec![(3, one(40.0)), (5, one(5.0))],
            pixels: [
                ("a/b.dds", 100.0),
                ("a/plain.dds", 1.0),
                ("a/c.dds", 5000.0),
                ("a/rope.dds", 9.0),
            ]
            .map(|(name, own)| (name.into(), Among { usual: [300.0, 700.0, 2600.0], ..one(own) }))
            .into(),
        };
        let mut report = Report::default();
        let shares = [("a/b.dds", 0.2), ("a/c.dds", 0.02), ("a/rope.dds", 0.001)];
        let shares = shares.map(|(name, own)| (name.to_string(), own)).into();
        shaped(&own, &shares, &mut report);
        assert!(report.fits.iter().filter(|own| own.ends_with("and no fault")).count() == 3);
        // One that gives only its colour, one that is not even twice as sharp as usual, and a rope.
        assert_eq!(report.fits.len(), 4, "{:#?}", report.fits);
        assert_eq!(report.fits[0], "slope of its roofs in degrees: 5.00 (usual 1.00 to 12)");
        // It reaches far beyond what is usual, and not even one tile.
        let near = Among { own: 0.9, usual: [0.0, 0.0, 0.1], ..one(0.9) };
        let mut low = Report::default();
        shaped(
            &Shaped { measures: vec![(3, one(0.1)), (4, near)], pixels: Vec::new() },
            &shares,
            &mut low,
        );
        assert!(low.stands_out.is_empty() && low.fits[0].ends_with("that does no harm"));
        assert!(report.stands_out[0].contains("40 (usual 1.00 to 12), more than 98 of 99"));
        assert!(
            report.stands_out[0]
                .ends_with("4.00. Make it lower. (2 of 99 of the game's own get this too.)")
        );
        assert!(
            report.stands_out[1].starts_with("b.dds, on 20 % of its surface: pixels")
                && report.stands_out[1].contains("blurred")
        );
    }

    #[test]
    fn each_goes_into_its_group() {
        let own = Compared {
            kind: 20,
            has_ground: true,
            glowing: 19,
            states: vec![(5, 19)],
            odd: vec![
                odd("the shader of a material", "unknown: 7", 0, 0),
                odd("format of the colour for x.fx", "BC1 (DXT1)", 0, 0),
                odd("detail of a mesh", "one level", 90, 3),
                odd("format of the metal for x.fx", "BC7", 100, 100),
            ],
            ..Compared::default()
        };
        let own = sorted(&own, Report::default());
        assert_eq!([own.broken.len(), own.stands_out.len(), own.fits.len()], [1, 4, 1]);
        assert!(own.stands_out[0].contains("none of 100") && own.stands_out[0].contains("as BC7"));
        assert!(own.stands_out[1].contains("only 3 of 100") && own.stands_out[1].contains("_lod1"));
        assert!(own.stands_out[2].contains("19 of 20"));
        // By what more of the game's own do, nobody is blamed.
        let weak = Odd { alarms: 11, ..odd("detail of a mesh", "one level", 90, 3) };
        let weak = sorted(&Compared { odd: vec![weak], ..Compared::default() }, Report::default());
        assert!(weak.stands_out.is_empty() && weak.fits.len() == 1);
        // Neither simpler meshes for afar nor one plain material of many.
        let plain = Odd { count: [1, 10], ..odd("metal of a material with x.fx", NONE, 0, 0) };
        let none = Odd { count: [2, 10], ..plain.clone() };
        let all = vec![odd("detail of a mesh", "several levels", 0, 0), plain, none];
        let all = sorted(&Compared { odd: all, ..Compared::default() }, Report::default());
        assert_eq!([all.stands_out.len(), all.fits.len()], [1, 2]);
        assert_eq!(folder_of("data/a/buildings/production/x/x.cfg"), Some("production"));
        let unit =
            sorted(&Compared { glowing: 9, kind: 9, ..Compared::default() }, Report::default());
        assert!(unit.stands_out.is_empty() && unit.about[0].contains("no ground"));
        assert!(own.lines().contains(&"  WILL NOT WORK: 1".to_string()));
    }
}
