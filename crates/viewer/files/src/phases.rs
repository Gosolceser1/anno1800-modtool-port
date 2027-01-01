//! What the phases of a volcano of Anno 117 switch on at the dummies of its .ifo (app/phase_effects_117.py).
//!
//! A dummy can have MetaTags: numbers of VisualEffectConfig assets. Such an asset lists the phases in which it runs,
//! the seconds after a phase begins, and its .cfg files. A VolcanoPhase names the sequence that it plays, and when. So
//! what is played says which phase it is, and that which effects there are.
//!
//! All of it is read from assets.xml and the .ifo. When which file is seen is the rule of CDummyVisualEffectsManager
//! (Anno117.exe): one of the files is drawn by lot (0x143170871, 0x14316fe96). With IsLooping it goes after
//! AverageEffectDuration (0x14316ffea, 0x14316fd00); FadeTime before that a pause begins (0x143171448), drawn from
//! MinTimeBetweenEffects to MaxTimeBetweenEffects (0x1431714fb), and after it the next file is drawn. The old one stays
//! beside the next until its time is over: the exe has no other fading here.
//! In one update the game begins only a share of what is due (0x1431707ac) and the rest in the next ones; here all at once.
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::catalogue::sources;
use crate::cfg::Node;
use crate::effect_run::Ends;
use crate::emitter::Run;
use crate::game::{Game, Which};
use crate::gate::Gate;
use crate::lava_117::Island;
use crate::mounts::tagged;
use crate::parts::{Around, Parts, Wish, whole};
use crate::people::sequence_117;
use crate::sequence::{Clock, Raised, Window};

/// Any one bit: the clock that is made here raises the same.
const BIT: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    pub guid: i64,
    pub name: String,
    /// The number of the sequence that it plays.
    pub sequence: i64,
    /// When it plays that, and how long the phase lasts, in its own seconds.
    pub start: f64,
    pub seconds: f64,
    /// The ambient that is there when it plays its sequence; "": that of the region.
    pub ambient: String,
    /// When its lava breaks out, in its own seconds.
    pub lava: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Effect {
    /// For each phase the seconds after which it begins.
    starts: Vec<(i64, f64)>,
    cfgs: Vec<String>,
    /// None: the one that is drawn stays.
    round: Option<Round>,
}

/// How an effect that repeats goes on, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Round {
    length: f64,
    /// The shortest and the longest pause.
    pause: [f64; 2],
    fade: f64,
}

#[derive(Debug, Default)]
pub struct Phases {
    phases: Vec<Phase>,
    effects: HashMap<i64, Effect>,
    /// The assets that erupt, and those of the kind River, whose lava `lava_117` finds.
    pub(crate) volcanoes: Vec<i64>,
    pub(crate) rivers: Vec<i64>,
    /// Read when the first of them is opened.
    pub(crate) islands: OnceLock<Result<Vec<Island>, String>>,
}

/// The files have milliseconds.
fn seconds(node: &Node, name: &str) -> f64 {
    node.find(name).and_then(|own| own.text.parse::<f64>().ok()).unwrap_or(0.0) / 1000.0
}

fn text<'a>(node: &'a Node, name: &str) -> &'a str {
    node.find(name).map_or("", |own| &own.text)
}

fn items<'a>(node: &'a Node, name: &str) -> impl Iterator<Item = &'a Node> {
    let own = node.find(name).into_iter().flat_map(|own| &own.children);
    own.filter(|own| own.name == "item")
}

impl Phase {
    /// None: it plays nothing.
    fn of(own: &Node, number: &impl Fn([&str; 3]) -> Option<i64>) -> Option<Self> {
        let played = own.find("phasesequence")?;
        let sequence = number(["action", "info", "variant"].map(|name| text(played, name)))?;
        let start = seconds(played, "starttime");
        let begun = items(own, "ambients").filter(|own| seconds(own, "blendstarttime") <= start);
        let lava = own.find("lavaconfig");
        let lava =
            lava.filter(|own| ["haslava", "fadesinlava"].iter().all(|name| text(own, name) == "1"));
        Some(Self {
            guid: text(own, "guid").parse().ok()?,
            name: text(own, "name").into(),
            sequence,
            start,
            seconds: seconds(own, "baseduration"),
            ambient: begun.last().map_or(String::new(), |own| text(own, "ambient").to_lowercase()),
            lava: lava.map(|own| seconds(own, "fadestarttime")),
        })
    }
}

impl Effect {
    fn of(own: &Node) -> Option<Self> {
        let own = own.find("visualeffectconfig")?;
        if text(own, "dummyvisibilitycondition") != "VolcanoPhase" {
            return None;
        }
        let starts = items(own, "activephases").filter_map(|one| {
            Some((text(one, "phaseguid").parse().ok()?, seconds(one, "starttime")))
        });
        let cfgs =
            items(own, "cfgs").map(|one| text(one, "cfgpath").replace('\\', "/").to_lowercase());
        let cfgs: Vec<String> = cfgs.filter(|own| !own.is_empty()).collect();
        let round = (text(own, "islooping") == "1").then(|| Round {
            length: seconds(own, "averageeffectduration"),
            pause: ["mintimebetweeneffects", "maxtimebetweeneffects"]
                .map(|name| seconds(own, name)),
            fade: seconds(own, "fadetime"),
        });
        Some(Self { starts: starts.collect(), cfgs, round })
    }

    /// For each file when it is seen, in seconds after the *phase* began its sequence. *random*: any whole number.
    fn windows(&self, phase: &Phase, random: &dyn Fn() -> u32) -> Vec<Vec<[f64; 2]>> {
        let mut shown = vec![Vec::new(); self.cfgs.len()];
        let begins = self.starts.iter().find(|own| own.0 == phase.guid);
        let (Some(begins), false) = (begins, shown.is_empty()) else { return shown };
        // As 0x1482f3710 draws from 0 to *last*, both included.
        let drawn = |last: u64| (u64::from(random()) * (last + 1)) >> 32;
        let (mut at, end) = ((begins.1 - phase.start).max(0.0), phase.seconds - phase.start);
        while at < end {
            let own = &mut shown[drawn(self.cfgs.len() as u64 - 1) as usize];
            let Some(Round { length, pause: [least, most], fade }) = self.round else {
                own.push([at, end]);
                break;
            };
            own.push([at, (at + length).min(end)]);
            let pause = least + drawn(((most - least).max(0.0) * 1000.0) as u64) as f64 / 1000.0;
            let next = at + (length - fade).max(0.0) + pause;
            if next <= at {
                break; // no file has such a round
            }
            at = next;
        }
        shown
    }
}

impl Phases {
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno117 {
            return Ok(Self::default());
        }
        let assets = game.together(sources(game.which).assets)?;
        let number = sequence_117(game)?;
        Ok(Self::of(&String::from_utf8_lossy(&assets), &number))
    }

    fn of(assets: &str, number: &impl Fn([&str; 3]) -> Option<i64>) -> Self {
        let mut own = Self::default();
        for asset in assets.split("<Asset>").skip(1) {
            let asset = asset.split_once("</Asset>").map_or(asset, |own| own.0);
            let template = asset.split_once("<Template>").and_then(|own| own.1.split_once('<'));
            match template.map(|own| own.0.trim()) {
                Some("River") => {
                    own.rivers.extend(text(&Node::read(asset), "guid").parse::<i64>().ok())
                }
                Some("VolcanoEruptionManagerBalancing") => {
                    let all =
                        asset.split("<VolcanoAsset>").skip(1).filter_map(|own| own.split_once('<'));
                    own.volcanoes.extend(all.filter_map(|own| own.0.trim().parse::<i64>().ok()));
                }
                Some("VolcanoPhase") => own.phases.extend(Phase::of(&Node::read(asset), number)),
                Some("VisualEffectConfig") => {
                    let node = Node::read(asset);
                    let guid = text(&node, "guid").parse().ok();
                    own.effects.extend(guid.zip(Effect::of(&node)));
                }
                _ => {}
            }
        }
        own
    }

    /// The one that plays that sequence.
    pub fn playing(&self, sequence: i64) -> Option<&Phase> {
        self.phases.iter().find(|own| own.sequence == sequence)
    }
}

/// Whether a phase switches something on at the object *cfg*.
pub fn belongs(cfg: &str, game: &Game) -> bool {
    game.which == Which::Anno117 && !tagged(cfg, game).is_empty()
}

/// Puts into *found* what the phase that plays switches on at the object *cfg*.
pub(crate) fn add(cfg: &str, around: &Around, wish: &Wish, game: &Game, found: &mut Parts) {
    let Some(sequence) = wish.play.sequence.filter(|_| game.which == Which::Anno117) else {
        return;
    };
    let tagged = tagged(cfg, game);
    if tagged.is_empty() {
        return;
    }
    let all = match game.phases() {
        Ok(own) => own,
        Err(why) => return found.missing.push(format!("the phases of the volcanoes: {why}")),
    };
    let Some(phase) = all.playing(sequence) else { return };
    for (tag, at) in tagged {
        let Some(effect) = all.effects.get(&tag) else { continue };
        let mut place = around.place;
        place.then(at);
        for (cfg, shown) in effect.cfgs.iter().zip(effect.windows(phase, wish.random)) {
            if shown.is_empty() {
                continue;
            }
            let wish = Wish { play: Default::default(), ..*wish };
            let cfg = game.loaded_cfg(cfg);
            let own = whole(&cfg, &Around { place, ..Around::default() }, &wish, game);
            take(own, &shown, phase.seconds - phase.start, found);
        }
    }
}

/// Its effects and lamps, seen only in the windows *shown*. Its models are not drawn.
fn take(own: Parts, shown: &[[f64; 2]], length: f64, found: &mut Parts) {
    let raised = shown.iter().map(|&[start, end]| Raised { bits: BIT, start, end }).collect();
    let clock = Arc::new(Clock { script: None, length, is_looped: false, speed: 1.0, raised });
    for mut effect in own.effects {
        effect.hung.iter_mut().for_each(|own| own.host = None);
        if effect.run == Run::Own {
            let of = |&[start, end]: &[f64; 2]| Window { effect: effect.entry, start, end };
            let windows = shown.iter().map(of).collect();
            effect.run = Run::Windows { clock: clock.clone(), windows, ends: Ends::Gone };
        }
        found.effects.push(effect);
    }
    for mut lamp in own.lamps {
        lamp.hung.iter_mut().for_each(|own| own.host = None);
        lamp.gates.push(Gate { need: BIT, clocks: vec![clock.clone()], ..Gate::default() });
        found.lamps.push(lamp);
    }
    found.unread_lamps += own.unread_lamps;
    found.missing.extend(own.missing);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phase_says_what_it_plays_and_when_its_effects_begin() {
        let text = "<Asset><Template>VolcanoPhase</Template><Values><Standard><GUID>7</GUID><Name>Two</Name>\
            </Standard><VolcanoPhase><Duration><BaseDuration>60000</BaseDuration></Duration><PhaseSequence>\
            <Action>Work</Action><Info>Attack</Info><Variant>1</Variant><StartTime>8000</StartTime>\
            </PhaseSequence></VolcanoPhase></Values></Asset>\
            <Asset><Template>VisualEffectConfig</Template><Values><Standard><GUID>9</GUID></Standard>\
            <VisualEffectConfig><DummyVisibilityCondition>VolcanoPhase</DummyVisibilityCondition><ActivePhases>\
            <Item><PhaseGUID>7</PhaseGUID><StartTime>18000</StartTime></Item></ActivePhases><CFGs>\
            <Item><CFGPath>data/A.cfg</CFGPath></Item><Item><CFGPath>data/b.cfg</CFGPath></Item></CFGs>\
            <IsLooping>1</IsLooping><AverageEffectDuration>15000</AverageEffectDuration>\
            <MinTimeBetweenEffects>2000</MinTimeBetweenEffects><MaxTimeBetweenEffects>4000\
            </MaxTimeBetweenEffects><FadeTime>5000</FadeTime>\
            </VisualEffectConfig></Values></Asset>";
        let own = Phases::of(text, &|named| (named == ["Work", "Attack", "1"]).then_some(3));
        let phase = own.playing(3).unwrap();
        assert_eq!((phase.start, phase.seconds, phase.lava), (8.0, 60.0, None));
        let effect = &own.effects[&9];
        assert_eq!(effect.cfgs, ["data/a.cfg", "data/b.cfg"]);
        let shown = effect.windows(phase, &|| 0);
        assert_eq!(shown[0], [[10.0, 25.0], [22.0, 37.0], [34.0, 49.0], [46.0, 52.0]]);
        assert!(shown[1].is_empty());
        let shown = effect.windows(phase, &|| u32::MAX);
        assert_eq!(shown[1], [[10.0, 25.0], [24.0, 39.0], [38.0, 52.0]]);
        let one = Effect { round: None, ..effect.clone() };
        assert_eq!(one.windows(phase, &|| 0), [vec![[10.0, 52.0]], vec![]]);
        assert!(own.playing(4).is_none());
    }

    /// ANNO_117: the folder of the game. What each phase of each volcano adds to it.
    #[test]
    #[ignore]
    fn the_volcanoes_have_their_smoke() {
        let game = Game::open(std::path::Path::new(&std::env::var("ANNO_117").unwrap())).unwrap();
        let all = game.phases().unwrap();
        println!("{:#?}, {} effects", all.phases, all.effects.len());
        let is_main = |own: &&str| own.contains("volcano") && own.ends_with(".cfg");
        for cfg in game.names().filter(|own| own.starts_with("data/")).filter(is_main) {
            let tags = tagged(cfg, &game).len();
            for phase in all.phases.iter().filter(|_| tags > 0) {
                let play =
                    crate::sequence::Play { sequence: Some(phase.sequence), ..Default::default() };
                let wish = Wish { play, variant: 0, ground: 0.0, random: &|| 1 };
                let mut found = Parts::default();
                add(cfg, &Around::default(), &wish, &game, &mut found);
                let (effects, lamps) = (found.effects.len(), found.lamps.len());
                println!(
                    "{cfg}: {}: {tags} tags, {effects} effects, {lamps} lamps, {:?}",
                    phase.name, found.missing
                );
            }
        }
    }
}
