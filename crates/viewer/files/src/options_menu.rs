//! The options menus of a game that have to do with the picture: which rows they have, how these are called, what can be
//! chosen and what the game says about them. All of it is in assets.xml (`SettingsMenu`) and the texts of the game.
//!
//! Each game has its menu in its own shape. Anno 1800 shows a help text for a row from another file, which is not read.
use std::collections::HashMap;

use crate::catalogue::{shown, sources};
use crate::cfg::Node;
use crate::game::{Game, Which};

const TEMPLATE: &str = "<Template>SettingsMenu</Template>";
/// A menu with one of these options is about the picture.
const ABOUT_PICTURES: [&str; 2] = ["GraphicsQuality", "VSync"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Headline,
    /// One of these, by its number.
    Choice(Vec<String>),
    Switch,
    Slider,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    /// The name of the option in the program of the game: `Shadow`. A headline has none.
    pub option: String,
    pub title: String,
    pub help: String,
    /// The picture beside the help, as assets.xml names it.
    pub picture: String,
    /// When the game shows the row; "" always.
    pub condition: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub rows: Vec<Row>,
}

/// `[Options Shadow]` of Anno 1800 and `Options.Shadow` of Anno 117.
fn option_of(source: &str) -> &str {
    let own = source.trim_matches(['[', ']']);
    let own = own.strip_prefix("Options").unwrap_or(own).trim_start_matches([' ', '.']);
    own.split_whitespace().next().unwrap_or("")
}

/// The first *name* below *node* that says something. The values lie in groups that can have the same name.
fn said<'a>(node: &'a Node, name: &str) -> &'a str {
    let own = |one: &'a Node| {
        if one.name == name && one.children.is_empty() { &one.text } else { said(one, name) }
    };
    node.children.iter().map(own).find(|own| !own.is_empty()).unwrap_or("")
}

struct Reader<'a> {
    which: Which,
    texts: &'a HashMap<String, String>,
}

impl Reader<'_> {
    fn text(&self, id: &str) -> String {
        self.texts.get(id).cloned().unwrap_or_default()
    }

    /// The row in *own*, which has a template and its values. *around*: what holds it; Anno 117 has the help there.
    fn row(&self, own: &Node, around: &Node) -> Option<Row> {
        let kind = own.value("template").strip_prefix("Option")?;
        let values = own.child("values")?;
        let value = |name: &str| said(values, name);
        let row = |kind, option: &str, title| Row {
            kind,
            option: option_of(option).into(),
            title: self.text(title),
            help: self.text(around.value("infopaneldescription")),
            picture: around.child("infopanelimage").map_or("", |own| said(own, "image")).into(),
            condition: around.value("visibilitycondition").into(),
        };
        Some(match kind {
            "Headline" => row(
                Kind::Headline,
                "",
                if self.is_117() { value("headline") } else { value("headlineheadline") },
            ),
            "Combobox" => {
                let entries = values.find("entries").map_or(&[][..], |own| &own.children);
                let entries = entries.iter().map(|own| self.text(own.value("text"))).collect();
                row(Kind::Choice(entries), value("indextextsource"), value("comboboxheadline"))
            }
            "Toggle" => row(Kind::Switch, value("toggletextsource"), value("toggleheadline")),
            "Slider" => row(Kind::Slider, value("valuetextsource"), value("sliderheadline")),
            _ => return None,
        })
    }

    fn is_117(&self) -> bool {
        self.which == Which::Anno117
    }

    fn rows(&self, node: &Node, found: &mut Vec<Row>) {
        for one in &node.children {
            // What only consoles have.
            let is_elsewhere = one.name == "alternativecontainer"
                || one
                    .child("visibleonplatform")
                    .is_some_and(|own| !own.text.split(';').any(|own| own == "PC"))
                || one.value("hideonplatform").split(';').any(|own| own == "PC");
            if is_elsewhere {
                continue;
            }
            match self.row(one, node) {
                Some(row) => found.push(row),
                None => self.rows(one, found),
            }
        }
    }

    fn menu(&self, asset: &str) -> Option<Menu> {
        let tree = Node::read(asset);
        let own = tree.find("settingsmenu")?;
        let mut rows = Vec::new();
        self.rows(own, &mut rows);
        let is_ours = |own: &Row| ABOUT_PICTURES.contains(&own.option.as_str());
        if !rows.iter().any(is_ours) {
            return None;
        }
        // Anno 117 has the name of the menu as its first headline.
        let title = match rows.first() {
            Some(own) if self.is_117() && own.kind == Kind::Headline => rows.remove(0).title,
            _ => self.text(own.find("settingstabtext").map_or("", |own| &own.text)),
        };
        Some(Menu { title, rows })
    }
}

/// The menus of the *game*, in the order of assets.xml. The shorter ones that Anno 117 shows at its first start have
/// options that were there before, and are left out.
pub fn menus(game: &Game) -> Result<Vec<Menu>, String> {
    let sources = sources(game.which);
    let assets = String::from_utf8_lossy(&game.bytes(sources.assets)?).into_owned();
    let reader = Reader { which: game.which, texts: &shown(game)? };
    let mut found: Vec<Menu> = Vec::new();
    for (at, _) in assets.match_indices(TEMPLATE) {
        let start = assets[..at].rfind("<Asset>").unwrap_or(at);
        let end = assets[at..].find("</Asset>").map_or(assets.len(), |own| at + own);
        let Some(menu) = reader.menu(&assets[start..end]) else { continue };
        let is_known =
            |row: &Row| found.iter().any(|own| own.rows.iter().any(|own| own.option == row.option));
        if !menu
            .rows
            .iter()
            .any(|row| ABOUT_PICTURES.contains(&row.option.as_str()) && is_known(row))
        {
            found.push(menu);
        }
    }
    if found.is_empty() {
        Err("NOT FOUND: the options menus of the game".into())
    } else {
        Ok(found)
    }
}

/// `DLSSFrameGen` as `dlss`, `frame`, `gen`.
fn words(name: &str) -> Vec<String> {
    let letters: Vec<char> = name.chars().collect();
    let mut found: Vec<String> = Vec::new();
    for (at, &letter) in letters.iter().enumerate() {
        if !letter.is_alphanumeric() {
            continue;
        }
        let before = at.checked_sub(1).map(|own| letters[own]);
        let is_next_small = letters.get(at + 1).is_some_and(|own| own.is_lowercase());
        let begins =
            letter.is_uppercase() && before.is_none_or(|own| !own.is_uppercase() || is_next_small);
        if begins || found.is_empty() {
            found.push(String::new());
        }
        found.last_mut().expect("one was just made").extend(letter.to_lowercase());
    }
    found
}

/// How well the *key* of a settings file fits the *option* of a menu: 0 not at all. The two have no common name in the
/// files, so this goes by the words: `NvidiaReflex` is `Reflex`, `Feedback` is `FeedbackQualityLevel`, `AntiAlias` `AA`.
pub fn fits(option: &str, key: &str) -> usize {
    let (option, key) = (words(option.strip_suffix("Index").unwrap_or(option)), words(key));
    if option.concat() == key.concat() {
        return usize::MAX;
    }
    let initials: String = option.iter().filter_map(|own| own.chars().next()).collect();
    if option.len() > 1 && key.concat() == initials {
        return option.len();
    }
    let many = option.len().min(key.len());
    let same = |one: &[String], other: &[String]| {
        one.iter()
            .zip(other)
            .all(|(one, other)| one.starts_with(other.as_str()) || other.starts_with(one.as_str()))
    };
    let begins = same(&option[..many], &key[..many]);
    let ends = same(&option[option.len() - many..], &key[key.len() - many..]);
    if begins || ends { many } else { 0 }
}

/// Which of the *keys* belongs to the *option*.
pub fn key_of<'a>(option: &str, keys: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let all = keys.map(|key| (fits(option, key), key)).filter(|own| own.0 > 0);
    // The first of the best.
    all.reduce(|best, own| if own.0 > best.0 { own } else { best }).map(|own| own.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::Quality;

    #[test]
    fn options_and_the_keys_of_the_files() {
        let keys = [
            "Water",
            "AA",
            "FeedbackQualityLevel",
            "Upscaling",
            "DLSS",
            "XeSS",
            "DLSSModel",
            "Reflex",
            "XeLL",
            "FrameGeneration",
            "DLSSFrameGenMode",
            "FSRFrameGenMode",
            "VSync",
        ];
        let of = |option| key_of(option, keys.into_iter()).unwrap_or("");
        assert_eq!(of("AntiAlias"), "AA");
        assert_eq!(of("Feedback"), "FeedbackQualityLevel");
        assert_eq!(
            (of("UpscalingIndex"), of("DLSS"), of("DLSSModel")),
            ("Upscaling", "DLSS", "DLSSModel")
        );
        assert_eq!((of("NvidiaReflex"), of("IntelXeLL")), ("Reflex", "XeLL"));
        assert_eq!(
            (of("FrameGenerationIndex"), of("DLSSFrameGenerationIndex")),
            ("FrameGeneration", "DLSSFrameGenMode")
        );
        assert_eq!((of("Resolution"), of("Terrain")), ("", ""));
        let keys = ["Anti-Aliasing", "SMAA", "PostEffects", "VSYNC", "FSRUpscaling"];
        let of = |option| key_of(option, keys.into_iter()).unwrap_or("");
        assert_eq!((of("AntiAlias"), of("Posteffects")), ("Anti-Aliasing", "PostEffects"));
        assert_eq!((of("VSync"), of("Upscaling")), ("VSYNC", "FSRUpscaling"));
    }

    #[test]
    fn the_shapes_of_the_two_games() {
        let texts: HashMap<String, String> =
            [("1", "Shadow Quality"), ("2", "Low"), ("3", "High"), ("4", "Graphics")]
                .into_iter()
                .map(|(id, text)| (id.into(), text.into()))
                .collect();
        let box_of = |source: &str| {
            format!(
                "<Template>OptionCombobox</Template><Values><OptionCombobox><Entries><Item><Text>2</Text></Item><Item>\
                 <Text>3</Text></Item></Entries><IndexTextsource>{source}</IndexTextsource></OptionCombobox><Combobox>\
                 <ComboboxHeadline>1</ComboboxHeadline></Combobox></Values>"
            )
        };
        let (one, other) = (box_of("[Options GraphicsQuality]"), box_of("Options.GraphicsQuality"));
        let old = format!(
            "<Asset><SettingsMenu><SettingsTabText>4</SettingsTabText><Item><Controls>{one}</Controls></Item></SettingsMenu>"
        );
        let new = format!(
            "<Asset><SettingsMenu><Item><Element><Template>OptionHeadline</Template><Values><Headline><Headline>4\
             </Headline></Headline></Values></Element></Item><Item><Element>{other}</Element></Item></SettingsMenu>"
        );
        for (which, text) in [(Which::Anno1800, old), (Which::Anno117, new)] {
            let menu = Reader { which, texts: &texts }.menu(&text).unwrap();
            assert_eq!((menu.title.as_str(), menu.rows.len()), ("Graphics", 1), "{which:?}");
            assert_eq!(menu.rows[0].kind, Kind::Choice(vec!["Low".into(), "High".into()]));
        }
    }

    /// `ANNO_GAMES`: folders with a game, `;` between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_menus_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let quality = Quality::read(&game);
            for own in &quality.settings {
                println!("SETTING {} up to {} own {}", own.name, own.largest, own.is_own);
            }
            for own in &quality.presets {
                println!("PRESET {} {:?} {}", own.name, own.levels.all, own.levels.street_life);
            }
            let found = menus(&game).unwrap();
            for menu in &found {
                println!("MENU {}", menu.title);
                for own in &menu.rows {
                    assert!(!own.title.is_empty(), "{own:?}");
                    let key =
                        key_of(&own.option, quality.settings.iter().map(|own| own.name.as_str()));
                    println!(
                        "  {:?} {} | {} | {key:?} | {} | {}",
                        own.kind, own.option, own.title, own.condition, own.picture
                    );
                }
            }
            assert_eq!(found.len(), if game.which == Which::Anno117 { 2 } else { 1 });
        }
    }
}
