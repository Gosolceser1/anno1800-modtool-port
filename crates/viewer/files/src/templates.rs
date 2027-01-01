//! What a material has in the fields that a .cfg or .prp leaves out: the defaults that the shipped shaders declare.
//!
//! Anno 1800 declares them in the effects, one set for each. The words of that grammar are read from its exe
//! (app/material_params.py tells how they were found). Anno 117 declares classes in .fxm files, and each group of a
//! material names its class: `<Normal [ModelCommon]>`.
use std::collections::{HashMap, HashSet};

use crate::cfg::Node;
use crate::effects::{self, Grammar, Sources};
use crate::game::{Game, Which};
use crate::operands::place;
use crate::program::Program;

const EFFECTS: &str = "data/shaders/fx/";
const CLASSES: &str = "data/shaders/materials/";

// The functions of Anno1800.exe that each hold one word of the grammar.
const MATERIAL: u64 = 0x1_41f5_a7b0;
const CATEGORY: u64 = 0x1_41f5_a3b0;
const DEFINE: u64 = 0x1_41f5_a4b0;
const TYPES: [u64; 13] = [
    0x1_41f5_a6f0,
    0x1_41f5_a5b0,
    0x1_41f5_a9f0,
    0x1_41f5_aa30,
    0x1_41f5_aa70,
    0x1_41f5_a6b0,
    0x1_41f5_a9b0,
    0x1_41f5_a630,
    0x1_41f5_a570,
    0x1_41f5_a3f0,
    0x1_41f5_a5f0,
    0x1_41f5_a370,
    0x1_41f5_a670,
];
/// How each of them begins: lea rdx, [word].
const WORD: &str = "4053 4883ec20 488b01 488d15???????? 488bd9 488bc8 ff5050 488b03 488b4818";

/// Values by the names of the fields in lower case, as the files write them.
pub(crate) type Template = HashMap<String, String>;

#[derive(Debug, Default)]
pub struct Templates {
    /// By the path of an effect (Anno 1800) or the name of a class in lower case (Anno 117).
    all: HashMap<String, Template>,
    /// Anno 1800: all that an effect declares, by its path, also what has no default.
    declared: HashMap<String, HashSet<String>>,
    /// Anno 117, by the path of the effect: what a class declares and this effect does not take.
    untaken: HashMap<String, HashSet<String>>,
    pub not_found: Vec<String>,
}

impl Templates {
    pub fn read(game: &Game) -> Self {
        let mut own = Self::default();
        match game.which {
            Which::Anno1800 => match of_effects(game) {
                Ok(all) => (own.all, own.declared) = all,
                Err(problem) => own.not_found.push(problem),
            },
            Which::Anno117 => {
                let mut all = HashMap::new();
                for (name, bytes) in
                    game.all(|name| name.starts_with(CLASSES) && name.ends_with(".fxm"))
                {
                    let text = bytes
                        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                        .unwrap_or_default();
                    match classes(&text) {
                        Some(found) => all.extend(found),
                        None => own.not_found.push(name),
                    }
                }
                own.untaken = untaken(&sources(game), &all);
                own.all = all.into_iter().map(|(name, class)| (name, class.defaults)).collect();
            }
        }
        if own.all.is_empty() {
            own.not_found.push("the defaults of the materials".into());
        }
        own
    }

    /// The fields of the material *node*, which the effect *effect* draws.
    pub(crate) fn fields<'a>(&'a self, node: &'a Node, effect: &str) -> Fields<'a> {
        let asked = match (self.declared.get(effect), self.untaken.get(effect)) {
            (Some(own), _) => Asked::Only(own),
            (_, Some(own)) => Asked::AllBut(own),
            _ => Asked::All,
        };
        Fields { node, templates: self.of(node, effect), asked }
    }

    /// The templates that fill the material *node*, which the effect *effect* draws.
    fn of(&self, node: &Node, effect: &str) -> Vec<&Template> {
        let mut classes: Vec<&str> =
            node.children.iter().filter_map(|one| class_of(&one.text)).collect();
        classes.sort_unstable();
        classes.dedup();
        let classes =
            classes.into_iter().map(str::to_lowercase).filter_map(|name| self.all.get(&name));
        self.all.get(effect).into_iter().chain(classes).collect()
    }
}

/// Which fields of a material count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Asked<'a> {
    All,
    /// Anno 1800 makes a block from what the effect declares (0x141e7ba20) and asks the file for each entry of it
    /// (0x141ec99b0), for the materials of a .cfg (0x141ca8e70) and of a .prp (0x141f05280).
    Only(&'a HashSet<String>),
    /// Anno 117: an effect names the classes and the options it takes (`MaterialRef ModelCommon[...]`), and a class
    /// says which option a field needs. Its shaders do not know another field. Which fields the program itself reads
    /// is not known: what no class declares counts.
    AllBut(&'a HashSet<String>),
}

/// The fields of a material: what its file says, and else what the shaders declare.
pub(crate) struct Fields<'a> {
    pub node: &'a Node,
    pub templates: Vec<&'a Template>,
    pub asked: Asked<'a>,
}

impl Fields<'_> {
    /// Whether the game asks for the field *name*; of a vector each number has one, `cDiffuseColor.r`.
    pub fn counts(&self, name: &str) -> bool {
        let whole = name.split_once('.').map_or(name, |own| own.0);
        match self.asked {
            Asked::All => true,
            Asked::Only(all) => all.contains(whole),
            Asked::AllBut(all) => !all.contains(whole),
        }
    }

    pub fn value(&self, name: &str) -> &str {
        Some(self.node.value(name))
            .filter(|own| !own.is_empty() && self.counts(name))
            .or_else(|| self.templates.iter().find_map(|one| one.get(name)).map(String::as_str))
            .unwrap_or("")
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.value(name).parse().ok()
    }

    pub fn is_on(&self, name: &str) -> bool {
        self.value(name) == "1"
    }

    pub fn color(&self, name: &str) -> Option<[f64; 3]> {
        let part = |part| self.number(&format!("{name}.{part}"));
        Some([part("r")?, part("g")?, part("b")?])
    }
}

/// `Common [ModelCommon]` names a class.
fn class_of(text: &str) -> Option<&str> {
    let (_, inside) = text.split_once('[')?;
    Some(inside.split_once(']')?.0.trim())
}

/// Add the default of a parameter. One of several numbers has a field for each.
fn add(template: &mut Template, kind: &str, name: &str, default: &str) {
    let value = |raw: &str| match raw.trim().trim_matches('"') {
        "true" => "1".to_string(),
        "false" => "0".to_string(),
        value => value.to_string(),
    };
    let parts: &[&str] = match (kind, kind.chars().last()) {
        ("color", _) => &["r", "g", "b"],
        (_, Some('2')) => &["x", "y"],
        (_, Some('3')) => &["x", "y", "z"],
        (_, Some('4')) => &["x", "y", "z", "w"],
        _ => &[],
    };
    let name = name.to_lowercase();
    let is_vector = kind == "color" || kind.starts_with("float") || kind.starts_with("int");
    if parts.is_empty() || !is_vector {
        template.entry(name).or_insert(value(default));
        return;
    }
    let inside = default
        .split_once('(')
        .and_then(|(_, rest)| Some(rest.rsplit_once(')')?.0))
        .unwrap_or(default);
    let numbers: Vec<&str> = inside.split(',').filter(|one| !one.trim().is_empty()).collect();
    for (at, part) in parts.iter().enumerate() {
        // A single number is meant for all of them.
        if let Some(number) = if numbers.len() == 1 { numbers.first() } else { numbers.get(at) } {
            template.entry(format!("{name}.{part}")).or_insert(value(number));
        }
    }
}

/// The texts of the shipped shaders by their path.
fn sources(game: &Game) -> HashMap<String, String> {
    let is_source = |name: &str| {
        name.starts_with("data/shaders/") && (name.ends_with(".fx") || name.ends_with(".fxh"))
    };
    let text = |(name, bytes): (String, Result<Vec<u8>, String>)| {
        Some((name, String::from_utf8_lossy(&bytes.ok()?).into_owned()))
    };
    game.all(is_source).into_iter().filter_map(text).collect()
}

/// The files that a shader takes in, as it writes them.
fn included(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix('#')?.split_once("include"))
        .filter_map(|(_, rest)| rest.split(['"', '<', '>']).nth(1))
}

type Declared = (HashMap<String, Template>, HashMap<String, HashSet<String>>);

fn of_effects(game: &Game) -> Result<Declared, String> {
    let program = Program::open(&game.exe())?;
    let word = |function| {
        let at = program.located(function, WORD).and_then(|(at, code)| place(at, &code, 16, 16));
        at.and_then(|at| program.long_text(at))
            .ok_or(format!("a word of the material grammar in {function:#x}"))
    };
    let (material, category, define) = (word(MATERIAL)?, word(CATEGORY)?, word(DEFINE)?);
    let types = TYPES.into_iter().map(word).collect::<Result<Vec<String>, String>>()?;
    let files = sources(game);
    let mut includes = HashMap::new();
    for (path, text) in &files {
        for target in included(text) {
            includes.insert((path.as_str(), target), beside(path, target));
        }
    }
    let sources = Sources {
        files: files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect(),
        includes: includes.iter().map(|(&from, to)| (from, to.as_str())).collect(),
    };
    let grammar = Grammar {
        material: &material,
        category: &category,
        define: &define,
        types: types.iter().map(String::as_str).collect(),
    };
    let paths: Vec<&str> = files
        .keys()
        .map(String::as_str)
        .filter(|name| name.starts_with(EFFECTS) && name.ends_with(".fx"))
        .collect();
    let found = effects::read(&paths, &sources, &grammar)
        .ok_or("the materials of the effects: a strange letter")?;
    let paths: Vec<String> = paths.into_iter().map(str::to_string).collect();
    let declared = paths.iter().cloned().zip(found.iter().map(names_of)).collect();
    Ok((paths.into_iter().zip(found.iter().map(template_of)).collect(), declared))
}

fn names_of(effect: &effects::Effect) -> HashSet<String> {
    effect.entries.iter().map(|entry| entry.name.to_lowercase()).collect()
}

fn template_of(effect: &effects::Effect) -> Template {
    let mut own = Template::new();
    // The last one that says it counts.
    for entry in effect.entries.iter().rev() {
        if let Some((_, default)) = entry.fields.iter().rfind(|(name, _)| name == "default") {
            add(&mut own, &entry.kind, &entry.name, default);
        }
    }
    own
}

/// The path that *target* means in the file *path*.
fn beside(path: &str, target: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    let target = target.replace('\\', "/");
    for part in target.split('/') {
        match part {
            ".." => drop(parts.pop()),
            "." | "" => {}
            part => parts.push(part),
        }
    }
    parts.join("/").to_lowercase()
}

/// Names, texts, single signs and conditions in square brackets, without the remarks.
fn words(text: &str) -> Vec<&str> {
    let (mut found, mut rest) = (Vec::new(), text.trim_start());
    while let Some(first) = rest.chars().next() {
        let length = match first {
            '/' if rest.starts_with("//") => rest.find('\n').unwrap_or(rest.len()),
            '/' if rest.starts_with("/*") => rest.find("*/").map_or(rest.len(), |end| end + 2),
            '[' => rest.find(']').map_or(rest.len(), |end| end + 1),
            '"' => rest[1..].find('"').map_or(rest.len(), |end| end + 2),
            sign if is_word(sign) => rest.find(|letter| !is_word(letter)).unwrap_or(rest.len()),
            sign => sign.len_utf8(),
        };
        if first != '/' {
            found.push(&rest[..length]);
        }
        rest = rest[length..].trim_start();
    }
    found
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '.' | '-' | '+')
}

/// A class of materials of Anno 117.
#[derive(Debug, Default, PartialEq)]
struct Class {
    defaults: Template,
    /// What each field needs, in lower case: one of these options for each list, of its sections and its own.
    needs: HashMap<String, Vec<Vec<String>>>,
}

/// The names in `[required: A, B]`; none for another condition.
fn required(condition: &str) -> Option<Vec<String>> {
    Some(options(condition.strip_prefix('[')?.trim_start().strip_prefix("required")?))
}

fn options(text: &str) -> Vec<String> {
    let lines = text.lines().filter_map(|line| line.split("//").next());
    let names = lines.flat_map(|line| line.split(|letter: char| !is_word(letter)));
    names.filter(|own| !own.is_empty()).map(str::to_string).collect()
}

/// `material Name [option: A] { section Common [required: A] { kind name [required: B] { default = 1, ... } ... } ... }`
fn classes(text: &str) -> Option<HashMap<String, Class>> {
    let words = words(text);
    let (mut found, mut at) = (HashMap::new(), 0);
    // A kind, a name, conditions and an opening bracket, from *at* on.
    let head = |at: usize| -> Option<(&str, &str, Vec<String>, usize)> {
        let (&kind, &name) = (words.get(at)?, words.get(at + 1)?);
        let many = words[at + 2..].iter().take_while(|own| own.starts_with('[')).count();
        let own = words[at + 2..at + 2 + many].iter().filter_map(|own| required(own));
        let end = at + 2 + many;
        (words.get(end) == Some(&"{")).then(|| (kind, name, own.flatten().collect(), end + 1))
    };
    while at < words.len() {
        let ("material", name, _, inside) = head(at)? else { return None };
        let (mut own, mut open) = (Class::default(), vec![Vec::new()]);
        at = inside;
        while !open.is_empty() {
            if *words.get(at)? == "}" {
                open.pop();
                at += 1;
                continue;
            }
            let (kind, field, needs, inside) = head(at)?;
            if kind == "section" {
                open.push(needs);
                at = inside;
                continue;
            }
            let end = inside + words[inside..].iter().position(|&word| word == "}")?;
            if let Some(default) = default_of(&words[inside..end]) {
                add(&mut own.defaults, kind, field, &default);
            }
            let all = open.iter().chain([&needs]).filter(|own| !own.is_empty()).cloned();
            own.needs.insert(field.to_lowercase(), all.collect());
            at = end + 1;
        }
        found.insert(name.to_lowercase(), own);
    }
    Some(found)
}

/// `MaterialRef Name[A, B];` in the shader *path* and in what it takes in: the classes and the options of each.
fn taken(path: &str, files: &HashMap<String, String>) -> HashMap<String, Vec<String>> {
    let (mut found, mut seen, mut next) = (HashMap::new(), HashSet::new(), vec![path.to_string()]);
    while let Some(path) = next.pop() {
        let Some(text) = files.get(&path).filter(|_| !seen.contains(&path)) else { continue };
        next.extend(included(text).map(|target| beside(&path, target)));
        if text.contains("MaterialRef") {
            for three in words(text).windows(3).filter(|own| own[0] == "MaterialRef") {
                let own: &mut Vec<String> = found.entry(three[1].to_lowercase()).or_default();
                if three[2].starts_with('[') {
                    own.extend(options(three[2]));
                }
            }
        }
        seen.insert(path);
    }
    found
}

/// For each effect that names a class: the fields of all classes that it does not take. Of a list with several options
/// one is enough here: whether the game wants all of them is not known.
fn untaken(
    files: &HashMap<String, String>,
    all: &HashMap<String, Class>,
) -> HashMap<String, HashSet<String>> {
    let effects = files.keys().filter(|own| own.starts_with(EFFECTS) && own.ends_with(".fx"));
    let of = |path: &String| {
        let taken = taken(path, files);
        let takes = |(class, options): (&String, &Vec<String>)| {
            let needs = all.get(class).into_iter().flat_map(|own| &own.needs);
            let is_met = |list: &Vec<String>| list.iter().any(|one| options.contains(one));
            let own = needs.filter(|(_, lists)| lists.iter().all(is_met));
            own.map(|(name, _)| name.clone()).collect::<Vec<_>>()
        };
        let own: HashSet<String> = taken.iter().flat_map(takes).collect();
        let names = all.values().flat_map(|class| class.needs.keys());
        let others = names.filter(|name| !own.contains(*name)).cloned().collect();
        (!taken.is_empty()).then(|| (path.clone(), others))
    };
    effects.filter_map(of).collect()
}

fn default_of(words: &[&str]) -> Option<String> {
    let at = words.windows(2).position(|two| two == ["default", "="])? + 2;
    let mut depth = 0;
    let own = words[at..].iter().take_while(|&&word| {
        depth += i32::from(word == "(") - i32::from(word == ")");
        word != "," || depth > 0
    });
    Some(own.copied().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_declares_its_defaults() {
        let text = "material Some [option: A, B]\n{ section One [required: A] { color cA { max = color(2.0), \
                    default = color(1.0) } // no {\n define B_ON { default = false, } float2 cC { default = \
                    float2(0.5, -1) } } Texture2D cD { default = \"a/b.png\" } }";
        let found = classes(text).unwrap();
        let own = &found["some"].defaults;
        let told = |name: &str| own.get(name).map(String::as_str);
        assert_eq!((told("ca.b"), told("b_on")), (Some("1.0"), Some("0")));
        assert_eq!(
            (told("cc.x"), told("cc.y"), told("cd")),
            (Some("0.5"), Some("-1"), Some("a/b.png"))
        );
        assert_eq!(classes("material Some { float"), None);
        assert_eq!(classes("material Some { float cA [required: B]"), None);
    }

    #[test]
    fn only_what_is_declared_counts() {
        let node = Node::read("<cOpacity>0.4</cOpacity><cTint.r>2</cTint.r>");
        let known = HashSet::from(["ctint".to_owned()]);
        let of = |asked| {
            let own = Fields { node: &node, templates: Vec::new(), asked };
            (own.value("copacity").to_owned(), own.value("ctint.r").to_owned())
        };
        let told = |opacity: &str, tint: &str| (opacity.to_owned(), tint.to_owned());
        assert_eq!(of(Asked::All), told("0.4", "2"));
        assert_eq!(of(Asked::Only(&known)), told("", "2"));
        assert_eq!(of(Asked::AllBut(&known)), told("0.4", ""));
    }

    #[test]
    fn an_effect_takes_what_its_options_open() {
        let class = "material Some [option: A] [option: B] { section One { float cFree { default = 1 } }\n\
                     section Two [required: A] { float cA { } float cAB [required:B] { } }\n\
                     section Three [required: B, C] { float cBC { } } }\nmaterial Other { float cO { } }";
        let files = [
            ("fx/one.fx", "MaterialRef Some[\n A, // B,\n];\n#include \"../include/x.fxh\""),
            ("include/x.fxh", "#include \"x.fxh\"\nMaterialRef Other;"),
            ("fx/two.fx", "MaterialRef Some[B];"),
            ("fx/three.fx", "float4 none;"),
        ];
        let files = files.map(|(path, text)| (format!("data/shaders/{path}"), text.to_string()));
        let found = untaken(&files.into(), &classes(class).unwrap());
        let of = |name: &str| {
            let own = found.get(&format!("{EFFECTS}{name}.fx"))?;
            let mut own: Vec<_> = own.iter().map(String::as_str).collect();
            own.sort_unstable();
            Some(own)
        };
        assert_eq!(of("one"), Some(vec!["cab", "cbc"]));
        assert_eq!(of("two"), Some(vec!["ca", "cab", "co"]));
        assert_eq!(of("three"), None);
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn the_effects_of_anno_1800_say_what_counts() {
        let open = |name: &str| {
            let folder = format!("C:/Program Files (x86)/Steam/steamapps/common/{name}");
            Game::open(folder.as_ref()).unwrap()
        };
        let node = Node::read("<cOpacity>0.4</cOpacity><cEmissiveColor.r>2</cEmissiveColor.r>");
        let game = open("Anno 1800");
        let shaders = game.shaders();
        for (effect, opacity, glow) in [
            ("model_pbr", "", "2"),
            ("model_water", "", ""),
            ("decal_terrain", "", ""),
            ("model_decal", "0.4", "2"),
            ("model_glass", "", ""),
        ] {
            let own = shaders.templates.fields(&node, &format!("{EFFECTS}{effect}.fx"));
            assert!(matches!(own.asked, Asked::Only(_)), "{effect}");
            let found = (own.value("copacity"), own.value("cemissivecolor.r"));
            assert_eq!(found, (opacity, glow), "{effect}");
        }
        for (effect, asks) in [
            ("prop_plant", true),
            ("prop_decal_detail", true),
            ("cloth", true),
            ("prop_decal", false),
        ] {
            let own = shaders.templates.fields(&node, &format!("{EFFECTS}{effect}.fx"));
            assert_eq!(own.counts("calpharef"), asks, "{effect}");
        }
        let game = open("Anno 117 - Pax Romana");
        let shaders = game.shaders();
        for (effect, opacity) in [
            ("model_pbr", ""),
            ("model_plant", ""),
            ("model_decal", "0.4"),
            ("decal_pbr", "0.4"),
            ("model_street", "0.4"),
        ] {
            let own = shaders.templates.fields(&node, &format!("{EFFECTS}{effect}.fx"));
            assert!(matches!(own.asked, Asked::AllBut(_)), "{effect}");
            assert_eq!(
                (own.value("copacity"), own.counts("shaderid")),
                (opacity, true),
                "{effect}"
            );
        }
    }

    #[test]
    fn a_material_names_its_classes() {
        let all = [("modelcommon".into(), Template::new())].into();
        let templates = Templates { all, ..Templates::default() };
        let node = Node::read("<A [ModelCommon]></A [ModelCommon]><B>B [ModelCommon]</B><C>1</C>");
        assert_eq!(templates.of(&node, "").len(), 1);
        assert_eq!(
            beside("data/shaders/fx/a.fx", "../include\\B.fxh"),
            "data/shaders/include/b.fxh"
        );
    }
}
