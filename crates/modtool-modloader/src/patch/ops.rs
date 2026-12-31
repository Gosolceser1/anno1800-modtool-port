//! The changes themselves: what the `<ModOps>` of a mod do to a file of the game, in the order in
//! which they stand there.
//!
//! Each game has its own reader for them, and they are kept apart: Anno 1800 `0x140194730` (reads
//! a list) and `0x140193320` (does one change), Anno 117 `0x14074a4c0` and `0x140748ee0`. What each
//! of them does step by step stands in the job answers 153 and 154
//! (`ANNO1800-FILE-TYPE-ENGINE-MAP.md`, `ANNO117-07-EXECUTABLE.md`), with what was read again in the exe.
use super::tree::{Kind, NONE, Place, TOP, Tree};
use super::xpath::{self, Value};
use crate::game::Which;
use crate::inside;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Where Anno 117 puts an `<Asset>`: the text at `0x14547b8c0` of its exe.
const ASSETS_117: &str = "/AssetList/Groups[Group/Assets][last()]/Group[Assets][last()]\
    /Assets[last()] | (/Group//Assets)[last()]";
/// The most times a group may be repeated: `0x140747e60` of Anno 117.
const MOST_REPEATS: usize = 1000;
/// Lists that name each other for ever: the games have no guard that was found.
const DEEPEST: usize = 32;

/// What a list may ask for besides the file.
pub struct Around<'a> {
    pub which: Which,
    /// The mods that are open, by their `ModID`.
    pub ids: &'a HashSet<String>,
    /// The options of the mods as they come, by `<ModID>.<option>`: Anno 117 only.
    pub options: &'a HashMap<String, String>,
    /// The mod the list belongs to: its `ModID` and its folder.
    pub id: &'a str,
    pub folder: &'a Path,
}

/// What became of the changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// How many were made, and how many wait for something that is not so.
    pub made: usize,
    pub unmet: usize,
    pub problems: Vec<String>,
    /// The assets that were changed or came new, by their numbers, in the order of the changes.
    pub touched: Vec<Touched>,
}

/// An asset that a list changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Touched {
    pub number: String,
    pub is_new: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Assets,
    Add,
    After,
    Before,
    Remove,
    Replace,
    Merge,
}

/// What a path in an operation is about before it says more.
#[derive(Clone, Debug)]
struct Within {
    /// A path of its own, before the other. Empty: nothing.
    helper: String,
}

struct Runner<'a> {
    tree: &'a mut Tree,
    around: &'a Around<'a>,
    told: Told,
    /// The list that is read, and how many brought it here.
    file: PathBuf,
    depth: usize,
}

/// Make all changes of the list at *file* in *tree*.
pub fn make(tree: &mut Tree, file: &Path, around: &Around) -> Told {
    let mut own = Runner {
        tree,
        around,
        told: Told::default(),
        file: PathBuf::new(),
        depth: 0,
    };
    own.lists(file, None);
    own.told
}

fn is(name: &[u8], wanted: &str) -> bool {
    // Both games compare without regard to capitals: 0x1443f1810 of 1800, 0x144f53c54 of 117.
    name.eq_ignore_ascii_case(wanted.as_bytes())
}

type Done<T> = Result<T, String>;

impl Runner<'_> {
    fn says(&mut self, at: Option<Place>, what: impl std::fmt::Display) {
        let file = self
            .file
            .strip_prefix(self.around.folder)
            .unwrap_or(&self.file);
        let line = at.map_or(String::new(), |own| format!(":{}", self.tree.line(own)));
        let text = format!("{}{line}: {what}", file.display()).replace('\\', "/");
        self.told.problems.push(text);
    }

    /// A whole list; *asked* is the line that names it, when another list does.
    fn lists(&mut self, file: &Path, asked: Option<Place>) {
        if self.depth == DEEPEST {
            self.says(asked, "lists that name each other");
            return;
        }
        let roots = crate::disk::read(file).and_then(|own| self.tree.adds(own));
        let before = std::mem::replace(&mut self.file, file.into());
        self.depth += 1;
        match roots.as_deref() {
            Ok([root, ..]) if is(self.tree.name(*root), "ModOps") => self.all_in(*root),
            Ok(_) => self.says(None, "its first element is not <ModOps>"),
            Err(why) => self.says(None, why),
        }
        self.depth -= 1;
        self.file = before;
    }

    fn all_in(&mut self, list: Place) {
        let all: Vec<Place> = self.tree.below(list).collect();
        for own in all {
            // `Skip` counts whatever it says: 0x140194930 of 1800, 0x14074a6cc of 117.
            if self.tree.kind(own) != Kind::Element || self.has(own, "Skip") {
                continue;
            }
            let name = self.tree.name(own).to_vec();
            let is_117 = self.around.which == Which::Anno117;
            let done = if is(&name, "ModOp") {
                self.for_each(own)
            } else if is(&name, "Group") || is(&name, "Include") {
                self.group(own, is(&name, "Include"))
            } else if is_117 && is(&name, "Asset") {
                self.does(
                    own,
                    What::Assets,
                    &Within::none(),
                    ASSETS_117,
                    Some(vec![own]),
                )
            } else if is_117 && is(&name, "Assets") {
                self.does(own, What::Assets, &Within::none(), ASSETS_117, None)
            } else {
                Err(format!("<{}> is no change", String::from_utf8_lossy(&name)))
            };
            if let Err(why) = done {
                self.says(Some(own), why);
            }
        }
    }

    fn says_of(&self, own: Place, name: &str) -> Option<String> {
        self.tree.attribute(own, name)
    }

    fn has(&self, own: Place, name: &str) -> bool {
        self.tree.attributes(own).iter().any(|own| own.0 == name)
    }

    fn group(&mut self, own: Place, is_include: bool) -> Done<()> {
        let most = match (self.around.which, self.says_of(own, "MaxRepeat")) {
            (Which::Anno117, Some(own)) => own.trim().parse().unwrap_or(1).clamp(1, MOST_REPEATS),
            _ => 1,
        };
        for _ in 0..most {
            if !self.is_met(own, &Within::none())? {
                break;
            }
            if !is_include {
                self.all_in(own);
                continue;
            }
            let file = self.says_of(own, "File").unwrap_or_default();
            // A first `/` is the folder of the mod. What leads out of that is refused before anybody
            // asks for it: that is our own rule, as mods come from strangers.
            let root = self.around.folder;
            let (from, named) = match file.strip_prefix('/') {
                Some(own) => (root, own),
                None => (self.file.parent().unwrap_or(root), &*file),
            };
            let path = inside::within(root, from, named)?;
            self.lists(&path, Some(own));
        }
        Ok(())
    }

    /// One change, for each of the assets it names.
    fn for_each(&mut self, own: Place) -> Done<()> {
        let (what, path, is_short) = self.what(own)?;
        let is_117 = self.around.which == Which::Anno117;
        let names = |name| self.says_of(own, name).filter(|own| !own.is_empty());
        let property = names("Property").filter(|_| is_117);
        let (numbers, template) = (names("GUID"), names("Template"));
        let given = [&numbers, &property, &template]
            .into_iter()
            .flatten()
            .count();
        if given > 1 {
            return Err("only one of GUID, Property and Template can be said".into());
        }
        let helpers = match (numbers, property, template) {
            (Some(own), ..) if is_short => own
                .split(',')
                .map(|own| format!("//Values[Standard/GUID='{own}']"))
                .collect(),
            (Some(own), ..) => own
                .split(',')
                .map(|own| format!("//Asset[Values/Standard/GUID='{own}']"))
                .collect(),
            (_, Some(own), _) => vec![format!("//{own}[../../Values]")],
            (_, _, Some(own)) => vec![format!("//Template[Name='{own}']")],
            _ if is_short && what == What::Add && path.is_empty() => {
                // 0x1407475b3 of Anno 117.
                return self.does(own, What::Assets, &Within::none(), ASSETS_117, None);
            }
            _ => vec![String::new()],
        };
        for helper in helpers {
            // One that fails does not keep the others from theirs.
            if let Err(why) = self.does(own, what, &Within { helper }, &path, None) {
                self.says(Some(own), why);
            }
        }
        Ok(())
    }

    /// What an operation does, where, and whether it says so in the short way of Anno 117.
    fn what(&self, own: Place) -> Done<(What, String, bool)> {
        let is_117 = self.around.which == Which::Anno117;
        let of = |name: &str| {
            [
                ("add", What::Add),
                ("addNextSibling", What::After),
                ("addPrevSibling", What::Before),
                ("remove", What::Remove),
                ("replace", What::Replace),
                ("merge", What::Merge),
            ]
            .into_iter()
            .chain(
                [
                    ("assets", What::Assets),
                    ("addAfter", What::After),
                    ("addBefore", What::Before),
                ]
                .into_iter()
                .filter(|_| is_117),
            )
            .find(|own| is(name.as_bytes(), own.0))
            .map(|own| own.1)
        };
        let path = self.says_of(own, "Path");
        if is_117 {
            let short = [
                ("Add", What::Add),
                ("Append", What::After),
                ("Prepend", What::Before),
                ("Remove", What::Remove),
                ("Replace", What::Replace),
                ("Merge", What::Merge),
            ];
            let mut said = short
                .into_iter()
                .filter_map(|(name, what)| Some((what, self.says_of(own, name)?, true)));
            if let Some(found) = said.next() {
                if said.next().is_some() || path.is_some() || self.has(own, "Type") {
                    return Err("it says twice what it does".into());
                }
                return Ok(found);
            }
        }
        let named = self.says_of(own, "Type").unwrap_or_default();
        let what = of(&named).ok_or_else(|| format!("\"{named}\" is no type of change"))?;
        Ok((what, path.unwrap_or_default(), false))
    }

    /// What *text* finds in the file.
    fn finds(&mut self, text: &str, within: &Within) -> Done<Value> {
        let text = text.trim();
        let text = text.strip_prefix('~').unwrap_or(text);
        match self.around.which {
            Which::Anno1800 => match within.numbered(text) {
                Some((within, text)) => self.finds_whole(&within.joined(text)),
                None => self.finds_whole(&within.joined(text)),
            },
            Which::Anno117 => {
                let text = self.with_options(text)?;
                self.finds_117(&text, within)
            }
        }
    }

    fn finds_whole(&mut self, text: &str) -> Done<Value> {
        let path = xpath::read(text).map_err(|why| format!("{text}: {why}"))?;
        xpath::finds(self.tree, &path, TOP).map_err(|why| format!("{text}: {why}"))
    }

    /// `@123/X` is `X` in the values of asset 123; what follows an asset, a property or a template
    /// is looked for from there: `0x140744a10` and `0x140748c50` of Anno 117.
    fn finds_117(&mut self, text: &str, within: &Within) -> Done<Value> {
        if let Some(rest) = text.strip_prefix('@') {
            let size = rest
                .find(|own: char| !own.is_ascii_digit())
                .unwrap_or(rest.len());
            if size == 0 {
                return Err(format!("{text}: no number behind @"));
            }
            let helper = format!("//Values[Standard/GUID='{}']", &rest[..size]);
            return self.finds_117(&rest[size..], &Within { helper });
        }
        if within.helper.is_empty() || text.starts_with("//") {
            return self.finds_whole(if text == "/" { "/*" } else { text });
        }
        let from = match self.finds_whole(&within.helper)? {
            Value::Nodes(own) => own,
            _ => Vec::new(),
        };
        let rest = text.trim_start_matches('/').trim_end_matches('/');
        let rest = match rest.strip_prefix(".[") {
            Some(own) => format!("self::node()[{own}"),
            None if rest.is_empty() => "self::node()".into(),
            None => rest.into(),
        };
        let path = xpath::read(&rest).map_err(|why| format!("{rest}: {why}"))?;
        let mut found = Vec::new();
        let mut known = HashSet::new();
        for own in from {
            match xpath::finds(self.tree, &path, own).map_err(|why| format!("{rest}: {why}"))? {
                Value::Nodes(own) => found.extend(own.into_iter().filter(|own| known.insert(*own))),
                other => return Ok(other),
            }
        }
        Ok(Value::Nodes(found))
    }

    /// `#mod` and `$option` as what they stand for: `0x140743aa0` of Anno 117.
    fn with_options(&self, text: &str) -> Done<String> {
        let is_first = |own: char| own.is_ascii_alphabetic() || own == '_';
        let is_next = |own: char| own.is_ascii_alphanumeric() || matches!(own, '_' | '-' | '.');
        let mut found = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(['#', '$']) {
            let name = &rest[at + 1..];
            let size = name.find(|own| !is_next(own)).unwrap_or(name.len());
            found.push_str(&rest[..at]);
            if !name.starts_with(is_first) {
                found.push_str(&rest[at..=at]);
                rest = name;
                continue;
            }
            let (name, after) = name.split_at(size);
            if rest[at..].starts_with('#') {
                let is_there = self.around.ids.contains(name);
                found.push_str(if is_there { "true()" } else { "false()" });
            } else {
                let own = format!("{}.{name}", self.around.id);
                let options = self.around.options;
                let value = options.get(&own).or_else(|| options.get(name));
                found.push_str(
                    match value.ok_or_else(|| format!("no option {name}"))?.as_str() {
                        "true" => "true()",
                        "false" => "false()",
                        own => own,
                    },
                );
            }
            rest = after;
        }
        found.push_str(rest);
        Ok(found)
    }

    /// Whether what *own* waits for is so.
    fn is_met(&mut self, own: Place, within: &Within) -> Done<bool> {
        let text = self.says_of(own, "Condition").unwrap_or_default();
        let text = text.trim();
        if text.is_empty() {
            return Ok(true);
        }
        let (is_wanted, text) = match text.strip_prefix('!') {
            Some(own) => (false, own),
            None => (true, text),
        };
        let is_so = match (self.around.which, text.strip_prefix('#')) {
            (Which::Anno1800, Some(id)) => self.around.ids.contains(id),
            _ => {
                let within = within.for_others(text, self.around.which);
                self.finds(text, &within)?.is_true()
            }
        };
        self.told.unmet += usize::from(is_so != is_wanted);
        Ok(is_so == is_wanted)
    }

    fn does(
        &mut self,
        own: Place,
        what: What,
        within: &Within,
        path: &str,
        brings: Option<Vec<Place>>,
    ) -> Done<()> {
        // The helper of an <Asset> is its own; it waits for nothing of its own either.
        if !self.is_met(own, within)? {
            return Ok(());
        }
        let content = match brings {
            Some(own) => own,
            None if what == What::Remove => Vec::new(),
            None => self.content(own, within)?,
        };
        let targets = match self.finds(path, within)? {
            Value::Nodes(own) => own,
            _ => return Err(format!("{path} finds no elements")),
        };
        if targets.is_empty() {
            if self.has(own, "AllowNoMatch") {
                return Ok(());
            }
            return Err(format!("nothing is at {}{path}", within.helper));
        }
        for target in targets {
            // What only gets a neighbour stays as it is.
            let is_beside = matches!(what, What::After | What::Before);
            if !(is_beside && self.tree.name(target) == b"Asset") {
                self.touches(target);
            }
            // What an earlier one took away stays away.
            if !self.tree.is_gone(target) && target != TOP {
                self.change(own, what, target, &content)?;
            }
        }
        self.told.made += 1;
        Ok(())
    }

    /// Keep in mind which asset *target* belongs to.
    fn touches(&mut self, target: Place) {
        let mut around = std::iter::successors(Some(target), |own| self.tree.above(*own));
        let asset = around.find(|own| self.tree.name(*own) == b"Asset");
        if let Some(number) = asset.and_then(|own| self.tree.number(own)) {
            self.keeps(&number, false);
        }
    }

    fn keeps(&mut self, number: &[u8], is_new: bool) {
        let number = String::from_utf8_lossy(number).trim().to_owned();
        if !self.told.touched.iter().any(|own| own.number == number) {
            self.told.touched.push(Touched { number, is_new });
        }
    }

    fn change(&mut self, own: Place, what: What, target: Place, content: &[Place]) -> Done<()> {
        let is_117 = self.around.which == Which::Anno117;
        match what {
            What::Assets | What::Add => {
                for &one in content {
                    let base = self.tree.child(one, b"BaseAssetGUID").filter(|_| is_117);
                    if let Some(base) = base {
                        self.behind_base(own, one, base);
                        continue;
                    }
                    let made = self.tree.copy(one);
                    self.tree.joins(made, target, NONE);
                    self.is_new(made)?;
                }
            }
            What::After => {
                let mut after = target;
                for &one in content {
                    after = self.behind(one, after)?;
                }
            }
            What::Before => {
                for &one in content {
                    let made = self.tree.copy(one);
                    self.tree.joins_before(made, target);
                    self.is_new(made)?;
                }
            }
            What::Remove => self.tree.goes(target),
            What::Replace => {
                // Each right behind the old one, so several come out the other way round, as in
                // both games: 0x140193320 of 1800, 0x14074a040 of 117.
                for &one in content {
                    self.behind(one, target)?;
                }
                self.tree.goes(target);
            }
            What::Merge => {
                let Some(&first) = content.first() else {
                    return Ok(());
                };
                // One element of the same name means the target itself. Both games look for it
                // again from above, by its name.
                let is_same = content.len() == 1
                    && self.tree.kind(first) == Kind::Element
                    && self.tree.name(first) == self.tree.name(target);
                let above = self.tree.above(target).filter(|_| is_same);
                self.merges(above.unwrap_or(target), content)?;
            }
        }
        Ok(())
    }

    /// A copy of *own* right behind *after*.
    fn behind(&mut self, own: Place, after: Place) -> Done<Place> {
        let above = self
            .tree
            .above(after)
            .ok_or("nothing can stand beside it")?;
        let made = self.tree.copy(own);
        self.tree.joins(made, above, after);
        self.is_new(made)?;
        Ok(made)
    }

    /// An asset right behind the one it is made after: `0x14074df80` of Anno 117.
    fn behind_base(&mut self, op: Place, own: Place, base: Place) {
        let number = String::from_utf8_lossy(&self.tree.text(base)).into_owned();
        let found = self.tree.with_number(number.as_bytes());
        if found.is_empty() {
            self.says(
                Some(op),
                format!("no asset {number}, after which another is made"),
            );
        }
        for base in found {
            if let Err(why) = self.behind(own, base) {
                self.says(Some(op), why);
            }
        }
    }

    /// What an operation brings: what stands in it, or what its `Content` finds, or both.
    fn content(&mut self, own: Place, within: &Within) -> Done<Vec<Place>> {
        let body: Vec<Place> = self.tree.below(own).collect();
        let text = self.says_of(own, "Content").unwrap_or_default();
        if text.trim().is_empty() {
            return Ok(body);
        }
        let within = within.for_others(text.trim(), self.around.which);
        let found = self.finds(&text, &within)?;
        self.filled(&body, found, b"ModOpContent", &text)
    }

    /// The *body* once for each of *found*, which stands where the body says *mark*.
    fn filled(
        &mut self,
        body: &[Place],
        found: Value,
        mark: &[u8],
        text: &str,
    ) -> Done<Vec<Place>> {
        let found = match found {
            Value::Nodes(own) => own,
            other => {
                let own = String::from_utf8_lossy(&other.text(self.tree)).into_owned();
                vec![self.tree.words(&own)?]
            }
        };
        if found.is_empty() {
            return Err(format!("its content is not there: {text}"));
        }
        if body.is_empty() {
            return Ok(found);
        }
        let holder = self.tree.adds(b"<ModOpTemp/>".to_vec())?[0];
        for own in found {
            for one in body {
                let made = self.tree.copy(*one);
                self.tree.joins(made, holder, NONE);
            }
            let place = self
                .tree
                .all(holder)
                .find(|own| self.tree.name(*own) == mark);
            let Some(place) = place else {
                return Err("it has a Content, but no place for it".into());
            };
            let above = self.tree.above(place).unwrap_or(holder);
            // Without the element itself: 0x14074ef23 of Anno 117.
            let is_bare = self.around.which == Which::Anno117 && self.has(place, "SkipParent");
            let brings = if is_bare {
                self.tree.below(own).collect()
            } else {
                vec![own]
            };
            let mut after = place;
            for own in brings {
                let made = self.tree.copy(own);
                self.tree.joins(made, above, after);
                after = made;
            }
            self.tree.goes(place);
        }
        Ok(self.tree.below(holder).collect())
    }

    /// Lay *content* over what is in *target*: `0x140195dd0` of 1800, `0x14074c870` of 117. Each
    /// is laid over the one with the same name, the second over the second; what the target does
    /// not have comes behind the others.
    fn merges(&mut self, target: Place, content: &[Place]) -> Done<()> {
        let is_117 = self.around.which == Which::Anno117;
        let is_text = |tree: &Tree, own: Place| tree.kind(own) == Kind::Text;
        let mut content = content;
        while let [first, rest @ ..] = content {
            let is_more = match self.around.which {
                Which::Anno1800 => !rest.is_empty(),
                Which::Anno117 => rest.iter().any(|own| !is_text(self.tree, *own)),
            };
            if !is_text(self.tree, *first) || !is_more {
                break;
            }
            content = rest;
        }
        let mut before: HashMap<Vec<u8>, usize> = HashMap::new();
        let mut had_item = false;
        for &own in content {
            let name = self.tree.name(own).to_vec();
            if is_117 && is(&name, "ModItem") {
                had_item |= self.item(target, own)?;
                continue;
            }
            let place = before.entry(name.clone()).or_default();
            let at = *place;
            *place += 1;
            if had_item {
                let name = String::from_utf8_lossy(&name).into_owned();
                self.says(
                    Some(own),
                    format!("<{name}> behind a <ModItem> is not taken"),
                );
                continue;
            }
            let known = self
                .tree
                .below(target)
                .filter(|own| self.tree.name(*own) == name)
                .nth(at);
            match known {
                Some(known) if is_text(self.tree, known) => self.tree.says(known, own),
                Some(known) => self.lays(known, own)?,
                None => {
                    let made = self.tree.copy(own);
                    self.tree.joins(made, target, NONE);
                    self.is_new(made)?;
                }
            }
        }
        Ok(())
    }

    fn lays(&mut self, known: Place, own: Place) -> Done<()> {
        self.tree.takes_attributes(known, own);
        let below: Vec<Place> = self.tree.below(own).collect();
        self.merges(known, &below)
    }

    /// The entry of a list that is known by one of its values: `0x14074cf2a` of Anno 117. Whether
    /// it was one.
    fn item(&mut self, target: Place, own: Place) -> Done<bool> {
        let Some(key) = self.says_of(own, "Merge") else {
            self.says(Some(own), "a <ModItem> without Merge");
            return Ok(false);
        };
        let which = if key.contains('=') {
            key
        } else {
            let value = self
                .tree
                .child(own, key.as_bytes())
                .map(|own| self.tree.text(own));
            let value = String::from_utf8_lossy(&value.unwrap_or_default()).into_owned();
            format!("{key}='{value}'")
        };
        if let Some(known) = self.entry(target, &which)? {
            // 0x140730650 takes the Merge away before the attributes go over.
            let made = self.tree.copy(own);
            self.tree.loses_attribute(made, "Merge");
            self.lays(known, made)?;
            return Ok(true);
        }
        let made = self.tree.adds(b"<Item/>".to_vec())?[0];
        self.tree.takes_attributes(made, own);
        self.tree.loses_attribute(made, "Merge");
        let below: Vec<Place> = self.tree.below(own).collect();
        for one in below {
            let one = self.tree.copy(one);
            self.tree.joins(one, made, NONE);
        }
        for (name, is_before) in [("Append", false), ("Prepend", true)] {
            let Some(which) = self.says_of(own, name) else {
                continue;
            };
            self.tree.loses_attribute(made, name);
            match self.entry(target, &which)? {
                Some(anchor) if is_before => self.tree.joins_before(made, anchor),
                Some(anchor) => self.tree.joins(made, target, anchor),
                None => {
                    // The game leaves it in the list under its name <ModItem>, which nobody reads.
                    self.says(Some(own), format!("{name}: no Item[{which}]"));
                    return Ok(true);
                }
            }
            return Ok(true);
        }
        self.tree.joins(made, target, NONE);
        self.is_new(made)?;
        Ok(true)
    }

    fn entry(&mut self, list: Place, which: &str) -> Done<Option<Place>> {
        let text = format!("Item[{which}]");
        let path = xpath::read(&text).map_err(|why| format!("{text}: {why}"))?;
        match xpath::finds(self.tree, &path, list).map_err(|why| format!("{text}: {why}"))? {
            Value::Nodes(own) => Ok(own.first().copied()),
            _ => Ok(None),
        }
    }

    /// The `<ModValue>` in what was just put in: `0x14074bcf0` of Anno 117.
    fn is_new(&mut self, own: Place) -> Done<()> {
        if self.tree.name(own) == b"Asset"
            && let Some(number) = self.tree.number(own)
        {
            self.keeps(&number, true);
        }
        if self.around.which != Which::Anno117 || self.tree.kind(own) != Kind::Element {
            return Ok(());
        }
        if !is(self.tree.name(own), "ModValue") {
            let below: Vec<Place> = self.tree.below(own).collect();
            return below.into_iter().try_for_each(|own| self.is_new(own));
        }
        let Some(above) = self.tree.above(own) else {
            return Ok(());
        };
        for (name, value) in self.tree.attributes(own) {
            if is(name.as_bytes(), "Merge") || is(name.as_bytes(), "Remove") {
                self.flags(above, &value, is(name.as_bytes(), "Remove"))?;
                break;
            } else if is(name.as_bytes(), "Insert") {
                self.inserts(above, own)?;
                break;
            }
        }
        self.tree.goes(own);
        Ok(())
    }

    /// Words with ";" between them, some more or some less: `0x14074b6b0` of Anno 117.
    fn flags(&mut self, above: Place, value: &str, is_less: bool) -> Done<()> {
        let words = self
            .tree
            .below(above)
            .find(|own| self.tree.kind(*own) == Kind::Text);
        let text = words.map_or_else(Vec::new, |own| self.tree.text(own));
        let text = String::from_utf8_lossy(&text).into_owned();
        let mut all: Vec<&str> = text.split(';').filter(|own| !own.is_empty()).collect();
        for own in value.split(';').filter(|own| !own.is_empty()) {
            if is_less {
                all.retain(|known| *known != own);
            } else if !all.contains(&own) {
                all.push(own);
            }
        }
        let made = self.tree.words(&all.join(";"))?;
        match (words, self.tree.first(above)) {
            (Some(words), _) => self.tree.says(words, made),
            (None, Some(first)) => self.tree.joins_before(made, first),
            (None, None) => self.tree.joins(made, above, NONE),
        }
        Ok(())
    }

    /// What a path finds or works out, in place of *own*: `0x14074bef8` of Anno 117.
    fn inserts(&mut self, above: Place, own: Place) -> Done<()> {
        let text = self.says_of(own, "Insert").unwrap_or_default();
        let text = self.with_options(text.trim())?;
        let found = if text.starts_with('/') || text.starts_with('@') {
            self.finds_117(&text, &Within::none())?
        } else {
            let path = xpath::read(&text).map_err(|why| format!("{text}: {why}"))?;
            xpath::finds(self.tree, &path, above).map_err(|why| format!("{text}: {why}"))?
        };
        let body: Vec<Place> = self.tree.below(own).collect();
        let mut content = self.filled(&body, found, b"ModValueContent", &text)?;
        if body.is_empty() {
            // The first of them, and what stands behind it: 0x14076d600.
            content = std::iter::successors(content.first().copied(), |own| self.tree.next(*own))
                .collect();
        }
        // A value takes the place of the words that stood there, not of elements.
        let is_alone = self
            .tree
            .below(above)
            .all(|own| self.tree.kind(own) != Kind::Element || is(self.tree.name(own), "ModValue"));
        // What is found goes in as a copy, also when it is one of those words.
        for one in &mut content {
            *one = self.tree.copy(*one);
        }
        if is_alone {
            let words: Vec<Place> = self
                .tree
                .below(above)
                .filter(|own| self.tree.kind(*own) == Kind::Text)
                .collect();
            words.into_iter().for_each(|own| self.tree.goes(own));
        }
        if !body.is_empty() {
            return self.merges(above, &content);
        }
        let mut after = own;
        for one in content {
            self.tree.joins(one, above, after);
            after = one;
        }
        Ok(())
    }
}

impl Within {
    fn none() -> Self {
        Self {
            helper: String::new(),
        }
    }

    /// As Anno 1800 puts a path together: `0x140192083`.
    fn joined(&self, path: &str) -> String {
        let slash = if path.starts_with('/') { "" } else { "/" };
        let whole = format!("{}{slash}{path}", self.helper);
        if whole == "/" {
            return "/*".into();
        }
        whole.strip_suffix('/').unwrap_or(&whole).into()
    }

    /// `@123/X` of Anno 1800 (`0x140190771`, its text `@%d`): `X` in the values of asset 123, when
    /// the change itself names no `GUID`; a `Template` does not count then. Else it is taken as it
    /// stands. The helper it gives, and what is left of *path*.
    fn numbered<'a>(&self, path: &'a str) -> Option<(Self, &'a str)> {
        let rest = path
            .strip_prefix('@')
            .filter(|_| !self.helper.starts_with("//Asset["))?;
        let size = rest
            .find(|own: char| !own.is_ascii_digit())
            .unwrap_or(rest.len());
        // The game writes the number anew and looks for that text: "@007" is none.
        let number: i32 = rest[..size].parse().ok()?;
        let helper = format!("//Values[Standard/GUID='{number}']");
        (number.to_string() == rest[..size]).then(|| (Self { helper }, &rest[size..]))
    }

    /// For a condition or a content: one that begins with `//` means the whole file, and in Anno
    /// 1800 (`0x14018f0e2`) all but those that begin with one `/`. `~` keeps it all the same.
    fn for_others(&self, path: &str, which: Which) -> Self {
        let is_whole = match which {
            Which::Anno1800 => !path.starts_with('/') || path.starts_with("//"),
            Which::Anno117 => path.starts_with("//") || path.starts_with('@'),
        };
        if is_whole && !path.starts_with('~') {
            Self::none()
        } else {
            self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::tree;

    const FILE: &str = "<AssetList><Groups><Group><Assets>\
        <Asset><Template>T</Template><Values><Standard><GUID>1</GUID><Name>one</Name></Standard>\
        <List><Item><Key>5</Key><Much>1</Much></Item><Item><Key>6</Key></Item></List>\
        <Flags>A;B</Flags><Work>50</Work></Values></Asset>\
        <Asset><Values><Standard><GUID>2</GUID></Standard></Values></Asset>\
        </Assets></Group></Groups></AssetList>";

    /// What the changes in *list* make of the file, in one line, and what is said of them.
    fn made(which: Which, list: &str) -> (String, Told) {
        let place = std::env::temp_dir().join(format!(
            "anno_ops_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&place).unwrap();
        let more = "<ModOps><ModOp Type='remove' Path=\"//Flags\"/></ModOps>";
        std::fs::write(place.join("more.include.xml"), more).unwrap();
        let file = place.join("assets.xml");
        std::fs::write(&file, format!("<ModOps>{list}</ModOps>")).unwrap();
        let mut own = Tree::read(FILE.into()).unwrap();
        let around = Around {
            which,
            ids: &["there".to_string()].into(),
            options: &[("me.yes".to_string(), "true".to_string())].into(),
            id: "me",
            folder: &place,
        };
        let told = make(&mut own, &file, &around);
        std::fs::remove_dir_all(&place).unwrap();
        let text = tree::together(FILE.as_bytes(), &own.pieces()).unwrap();
        (String::from_utf8(text).unwrap().replace('\n', ""), told)
    }

    /// What a mod gets that includes *named* from its list in `a/`, with a list outside that would
    /// change the file: by the drive, by `..`, by a link. *packs* the folder of the mod first.
    fn reaches(which: Which, named: &[String], packs: bool) -> (String, Told) {
        use crate::disk::tests::packed;
        let place =
            std::env::temp_dir().join(format!("anno_out_{which:?}_{packs}_{}", std::process::id()));
        _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(place.join("mod/a")).unwrap();
        std::fs::create_dir_all(place.join("private")).unwrap();
        let bad = "<ModOps><ModOp Type='remove' Path='//Flags'/></ModOps>";
        std::fs::write(place.join("secret.xml"), bad).unwrap();
        std::fs::write(place.join("private/secret.xml"), bad).unwrap();
        let far = place.to_str().unwrap();
        let line = |own: &String| format!("<Include File=\"{}\"/>", own.replace("FAR", far));
        let list: String = named.iter().map(line).collect();
        let list = format!("<ModOps>{list}<Include File='../in.xml'/></ModOps>");
        let good = "<ModOps><ModOp Type='remove' Path='//Work'/></ModOps>";
        let folder = if packs {
            let files = [
                ("a/assets.xml", list.as_bytes(), 0),
                ("in.xml", good.as_bytes(), 0),
            ];
            std::fs::write(place.join("mod.zip"), packed(&files)).unwrap();
            place.join("mod.zip")
        } else {
            std::fs::write(place.join("mod/a/assets.xml"), &list).unwrap();
            std::fs::write(place.join("mod/in.xml"), good).unwrap();
            crate::inside::tests::link(&place.join("mod/a/out"), &place.join("private"));
            place.join("mod")
        };
        let mut own = Tree::read(FILE.into()).unwrap();
        let (ids, options) = (HashSet::new(), HashMap::new());
        let around = Around {
            which,
            ids: &ids,
            options: &options,
            id: "me",
            folder: &folder,
        };
        let told = make(&mut own, &folder.join("a/assets.xml"), &around);
        _ = std::fs::remove_dir(place.join("mod/a/out"));
        std::fs::remove_dir_all(&place).unwrap();
        let text = tree::together(FILE.as_bytes(), &own.pieces()).unwrap();
        (String::from_utf8(text).unwrap(), told)
    }

    #[test]
    fn no_include_leads_out_of_the_mod() {
        let more = [
            "../../secret.xml",
            "/../secret.xml",
            "/a/../../secret.xml",
            "..\\..\\secret.xml",
            "FAR/secret.xml",
            "FAR\\secret.xml",
            "/FAR/secret.xml",
            "\\\\?\\FAR\\secret.xml",
        ];
        // `../secret.xml` and `/secret.xml` from `a/` stay in the mod: nothing is there.
        let ways = crate::inside::tests::WAYS.iter().filter(|own| {
            !matches!(
                **own,
                "../secret.xml" | "..\\secret.xml" | "a/../../secret.xml" | "/secret.xml"
            )
        });
        let ways: Vec<String> = ways.chain(&more).map(|own| (*own).into()).collect();
        for which in [Which::Anno1800, Which::Anno117] {
            for packs in [false, true] {
                let mut ways = ways.clone();
                if !packs {
                    ways.push("out/secret.xml".into());
                }
                let (text, told) = reaches(which, &ways, packs);
                assert!(
                    text.contains(FLAGS),
                    "{which:?}: a list outside was read: {told:?}"
                );
                // The rest of the mod is done.
                assert!(!text.contains("<Work>") && told.made == 1, "{told:?}");
                assert_eq!(told.problems.len(), ways.len(), "{:#?}", told.problems);
                for (own, way) in told.problems.iter().zip(&ways) {
                    assert!(own.contains(inside::REFUSED), "{way}: {own}");
                }
            }
        }
    }

    /// FILE with one part of it as another.
    fn with(from: &str, to: &str) -> String {
        assert!(FILE.contains(from));
        FILE.replacen(from, to, 1)
    }

    fn all_well(which: Which, list: &str, wanted: &str) {
        let (text, told) = made(which, list);
        assert_eq!(text, wanted, "{which:?}: {list}");
        assert_eq!(told.problems, Vec::<String>::new(), "{list}");
    }

    const FLAGS: &str = "<Flags>A;B</Flags>";

    #[test]
    fn both_games_do_the_long_ones() {
        for which in [Which::Anno1800, Which::Anno117] {
            for (kind, wanted) in [
                ("add", "<Flags>A;B<X/><Y/></Flags>"),
                ("AddNextSibling", "<Flags>A;B</Flags><X/><Y/>"),
                ("addPrevSibling", "<X/><Y/><Flags>A;B</Flags>"),
                ("replace", "<Y/><X/>"),
                ("merge", "<Flags>A;B<X/><Y/></Flags>"),
            ] {
                let list =
                    format!("<ModOp Type='{kind}' GUID='1' Path='/Values/Flags'><X/> <Y/></ModOp>");
                all_well(which, &list, &with(FLAGS, wanted));
            }
            let list = "<ModOp GUID='1' Type='remove' Path='/Values/Flags'/>";
            all_well(which, list, &with(FLAGS, ""));
            let list = "<Include File='more.include.xml' Condition='#there'/>";
            all_well(which, list, &with(FLAGS, ""));
            let list = "<ModOp Skip='1' Type='what'/><Group Condition='!#there'><ModOp/></Group>";
            all_well(which, list, FILE);
        }
    }

    #[test]
    fn a_merge_lays_the_second_over_the_second() {
        let list = "<ModOp Type='merge' GUID='1' Path='/Values/List'><List>\
            <Item/><Item><Key>7</Key><New a='1'/></Item><Item><Key>8</Key></Item></List></ModOp>";
        let wanted = with(
            "<Item><Key>6</Key></Item>",
            "<Item><Key>7</Key><New a='1'/></Item><Item><Key>8</Key></Item>",
        );
        for which in [Which::Anno1800, Which::Anno117] {
            all_well(which, list, &wanted);
        }
    }

    #[test]
    fn it_knows_which_assets_it_touches() {
        let list = "<ModOp Type='add' GUID='1' Path='/Values/Flags'><X/></ModOp>\
            <ModOp Type='remove' GUID='1' Path='/Values/Flags'/>\
            <ModOp Type='addNextSibling' GUID='1'>\
            <Asset><Values><Standard><GUID>77</GUID></Standard></Values></Asset></ModOp>";
        for which in [Which::Anno1800, Which::Anno117] {
            let touched = made(which, list).1.touched;
            let own: Vec<_> = touched
                .iter()
                .map(|own| (&*own.number, own.is_new))
                .collect();
            assert_eq!(own, [("1", false), ("77", true)], "{which:?}");
        }
    }

    #[test]
    fn content_comes_from_the_file() {
        let list = "<ModOp Type='replace' GUID='1' Path='/Values/Flags' \
            Content=\"//Item[Key &gt; 4]/Key\"><F><ModOpContent/></F></ModOp>";
        let wanted = with(FLAGS, "<F><Key>6</Key></F><F><Key>5</Key></F>");
        for which in [Which::Anno1800, Which::Anno117] {
            all_well(which, list, &wanted);
        }
    }

    #[test]
    fn a_number_stands_for_the_values_of_an_asset() {
        for which in [Which::Anno1800, Which::Anno117] {
            let list = "<ModOp Type='remove' Path='@1/Flags' Condition='@1/List'/>";
            all_well(which, list, &with(FLAGS, ""));
            let list = "<ModOp Type='replace' GUID='1' Path='/Values/Flags' \
                Content=\"@1/List/Item[Key='6']/Key\"/>";
            all_well(which, list, &with(FLAGS, "<Key>6</Key>"));
        }
        for wrong in ["GUID='1' Path='@1/Flags'", "Path='@01/Flags'"] {
            let (text, told) = made(Which::Anno1800, &format!("<ModOp Type='remove' {wrong}/>"));
            assert_eq!((text.as_str(), told.problems.len()), (FILE, 1), "{wrong}");
        }
    }

    #[test]
    fn several_numbers_are_several_changes() {
        let list = "<ModOp Type='add' GUID='1,3,2' Path='/Values/Standard'><X/></ModOp>";
        for which in [Which::Anno1800, Which::Anno117] {
            let (text, told) = made(which, list);
            assert_eq!(text.matches("<X/></Standard>").count(), 2, "{text}");
            assert_eq!((told.made, told.problems.len()), (2, 1));
            assert!(
                told.problems[0].starts_with("assets.xml:1: nothing is at"),
                "{told:?}"
            );
        }
    }

    #[test]
    fn the_short_ones_are_of_anno_117() {
        let which = Which::Anno117;
        let list = "<ModOp GUID='1' Remove='Flags'/>";
        all_well(which, list, &with(FLAGS, ""));
        assert_eq!(made(Which::Anno1800, list).1.problems.len(), 1);
        let list = "<ModOp Property='List' Append=\".[Item/Key='6']\"><X/></ModOp>";
        all_well(which, list, &with("</List>", "</List><X/>"));
        let list =
            "<ModOp Append=\"@1/List/Item[Key='5']\" Condition='$yes and #there'><X/></ModOp>";
        all_well(which, list, &with("</Item><Item>", "</Item><X/><Item>"));
        let asset = |own: &str| {
            format!("<Asset>{own}<Values><Standard><GUID>3</GUID></Standard></Values></Asset>")
        };
        let last = "</Values></Asset></Assets>";
        let end = format!("</Values></Asset>{}</Assets>", asset(""));
        all_well(which, &asset(""), &with(last, &end));
        all_well(
            which,
            &format!("<ModOp Add=''>{}</ModOp>", asset("")),
            &with(last, &end),
        );
        let own = asset("<BaseAssetGUID>1</BaseAssetGUID>");
        let one = "</Work></Values></Asset>";
        all_well(which, &own, &with(one, &format!("{one}{own}")));
    }

    #[test]
    fn values_and_entries_are_of_anno_117() {
        let which = Which::Anno117;
        let list = "<ModOp GUID='1' Merge='Flags'><Flags><ModValue Merge='B;C'/></Flags></ModOp>\
            <ModOp GUID='1' Merge='Flags'><Flags><ModValue Remove='A'/></Flags></ModOp>";
        all_well(which, list, &with("A;B", "B;C"));
        let list = "<ModOp GUID='1' Merge='Work'><Work><ModValue Insert='self::node() * 2'/></Work>\
            </ModOp>";
        all_well(which, list, &with("50", "100"));
        let list = "<ModOp GUID='1' Merge='List'><List><ModItem Merge='Key'><Key>5</Key>\
            <Much>9</Much></ModItem><ModItem Merge='Key' Prepend=\"Key='6'\"><Key>7</Key></ModItem>\
            </List></ModOp>";
        let wanted = with(
            "<Much>1</Much></Item>",
            "<Much>9</Much></Item><Item><Key>7</Key></Item>",
        );
        all_well(which, list, &wanted);
    }
}
