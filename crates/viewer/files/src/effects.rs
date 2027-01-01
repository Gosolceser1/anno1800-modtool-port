//! The material blocks of Anno 1800's shipped effects (.fx): the preprocessor, the words and
//! the parser of app/material_params.py (`_fx_preprocess`, `_fx_tokenize`,
//! `parse_fx_materials`), for all effects at once and on all cores.
//!
//! None comes back where Python could judge a character or a number differently: a letter
//! outside ASCII in a word, a number with "_" or a very long one, a control character.
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

const DEEPEST: usize = 64; // includes inside each other, as in Python

pub struct Sources<'a> {
    /// The text of each file that was read, by its path.
    pub files: HashMap<&'a str, &'a str>,
    /// Which path an #include means: (the file it stands in, its target).
    pub includes: HashMap<(&'a str, &'a str), &'a str>,
}

/// The words of the engine's material grammar.
pub struct Grammar<'a> {
    pub material: &'a str,
    pub category: &'a str,
    pub define: &'a str,
    pub types: Vec<&'a str>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Material {
    pub kind: String,
    pub name: String,
    pub material: String,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, PartialEq)]
pub enum Problem {
    Told(String),
    /// A word that does not belong into a material: Python writes it its own way.
    Unexpected {
        material: String,
        word: String,
    },
}

#[derive(Debug, Default, PartialEq)]
pub struct Effect {
    pub entries: Vec<Material>,
    pub problems: Vec<Problem>,
}

/// The materials of each of *effects*, which are paths of `sources.files`.
pub fn read(effects: &[&str], sources: &Sources, grammar: &Grammar) -> Option<Vec<Effect>> {
    let control = |letter: char| letter < ' ' && !matches!(letter, '\t'..='\r');
    if sources.files.values().any(|text| text.contains(control)) {
        return None;
    }
    let lines = sources.files.iter().map(|(&path, text)| (path, lines_of(text))).collect();
    let next = AtomicUsize::new(0);
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get()).min(effects.len());
    let mut done: Vec<(usize, Option<Effect>)> = thread::scope(|scope| {
        let running: Vec<_> = (0..cores)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let number = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&path) = effects.get(number) else { break mine };
                        mine.push((number, effect(path, &lines, sources, grammar)));
                    }
                })
            })
            .collect();
        running.into_iter().flat_map(|one| one.join().expect("an effect")).collect()
    });
    done.sort_by_key(|(number, _)| *number);
    done.into_iter().map(|(_, effect)| effect).collect()
}

type Lines<'a> = HashMap<&'a str, Vec<String>>;

fn effect(path: &str, lines: &Lines, sources: &Sources, grammar: &Grammar) -> Option<Effect> {
    let strange = Cell::new(false);
    let mut reader = Preprocessor {
        lines,
        sources,
        strange: &strange,
        defines: HashMap::new(),
        output: String::new(),
        problems: Vec::new(),
    };
    reader.file(path, lines.get(path)?, 0)?;
    let Preprocessor { mut output, problems, .. } = reader;
    output.pop(); // the line break is between the lines, not behind the last
    let words = words(&output, &strange);
    if strange.get() {
        return None;
    }
    let mut found =
        Effect { entries: Vec::new(), problems: problems.into_iter().map(Problem::Told).collect() };
    materials(&words, grammar, &mut found);
    Some(found)
}

/// Block comments blanked, lines that end in a backslash joined.
fn lines_of(source: &str) -> Vec<String> {
    let mut plain = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(from) = rest.find("/*") {
        let Some(length) = rest[from + 2..].find("*/") else { break };
        let end = from + 2 + length + 2;
        plain.push_str(&rest[..from]);
        plain.extend(rest[from..end].matches('\n'));
        rest = &rest[end..];
    }
    plain.push_str(rest);
    let plain = plain.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut pending: Option<String> = None;
    for line in plain.split('\n') {
        let (part, goes_on) = match line.strip_suffix('\\') {
            Some(part) => (part, true),
            None => (line, false),
        };
        let mut whole = pending.take().unwrap_or_default();
        whole.push_str(part);
        if goes_on {
            whole.push(' ');
            pending = Some(whole);
        } else {
            lines.push(whole);
        }
    }
    lines.extend(pending);
    lines
}

fn without_comment(line: &str) -> &str {
    let cut = [line.find("//"), line.find("/*")].into_iter().flatten().min();
    &line[..cut.unwrap_or(line.len())]
}

fn in_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_'
}

fn first_word<'a>(text: &'a str, strange: &Cell<bool>) -> &'a str {
    let length = text.find(|letter| !in_word(letter)).unwrap_or(text.len());
    if text[length..].starts_with(|letter: char| !letter.is_ascii()) {
        strange.set(true);
    }
    &text[..length]
}

/// Python's int(); None where it raises ValueError.
fn whole_number(text: &str, strange: &Cell<bool>) -> Option<i64> {
    let text = text.trim();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.starts_with(|letter: char| letter.is_ascii_digit() || !letter.is_ascii())
        && digits.contains(|letter: char| letter == '_' || !letter.is_ascii())
    {
        strange.set(true);
    }
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = text.parse().ok();
    if number.is_none() {
        strange.set(true);
    }
    number
}

struct Branch {
    taking: bool,
    taken: bool,
    parent: bool,
}

struct Preprocessor<'a> {
    lines: &'a Lines<'a>,
    sources: &'a Sources<'a>,
    strange: &'a Cell<bool>,
    defines: HashMap<&'a str, &'a str>,
    output: String,
    problems: Vec<String>,
}

impl<'a> Preprocessor<'a> {
    fn file(&mut self, path: &str, lines: &'a [String], depth: usize) -> Option<()> {
        if depth > DEEPEST {
            self.problems.push(format!("{path}: include depth limit"));
            return Some(());
        }
        let mut stack: Vec<Branch> = Vec::new();
        for raw in lines {
            let live = stack.last().is_none_or(|branch| branch.taking && branch.parent);
            let Some(line) = raw.trim_start().strip_prefix('#') else {
                if live {
                    self.output.push_str(raw);
                    self.output.push('\n');
                }
                continue;
            };
            let directive = without_comment(line).trim_start();
            let word = first_word(directive, self.strange);
            let rest = directive[word.len()..].trim();
            match word {
                "ifdef" | "ifndef" => {
                    let known = rest
                        .split_whitespace()
                        .next()
                        .is_some_and(|name| self.defines.contains_key(name));
                    let value = known == (word == "ifdef");
                    stack.push(Branch { taking: value, taken: value, parent: live });
                }
                "if" => {
                    let value = live && self.holds(rest);
                    stack.push(Branch { taking: value, taken: value, parent: live });
                }
                "elif" => match stack.pop() {
                    None => self.problems.push(format!("{path}: #elif without #if")),
                    Some(Branch { taken, parent, .. }) => {
                        let value = !taken && parent && self.holds(rest);
                        stack.push(Branch { taking: value, taken: taken || value, parent });
                    }
                },
                "else" => match stack.pop() {
                    None => self.problems.push(format!("{path}: #else without #if")),
                    Some(Branch { taken, parent, .. }) => {
                        stack.push(Branch { taking: !taken, taken: true, parent })
                    }
                },
                "endif" => {
                    if stack.pop().is_none() {
                        self.problems.push(format!("{path}: #endif without #if"));
                    }
                }
                "define" if live => {
                    let name = first_word(rest, self.strange);
                    if !name.is_empty() {
                        self.defines.insert(name, rest[name.len()..].trim());
                    }
                }
                "undef" if live => {
                    self.defines.remove(first_word(rest, self.strange));
                }
                "include" if live => {
                    let target = target(rest);
                    let resolved = *self.sources.includes.get(&(path, target))?;
                    match self.lines.get(resolved) {
                        Some(lines) => self.file(resolved, lines, depth + 1)?,
                        None => {
                            self.problems.push(format!("{path}: #include \"{target}\" not found"))
                        }
                    }
                }
                _ => {}
            }
        }
        if !stack.is_empty() {
            self.problems.push(format!("{path}: unclosed #if/#ifdef/#ifndef"));
        }
        Some(())
    }

    fn holds(&self, expression: &str) -> bool {
        let text = expression.split("//").next().unwrap_or("");
        Condition { rest: text, defines: &self.defines, strange: self.strange }
            .either()
            .is_some_and(|value| value != 0)
    }
}

/// What an #include names: between quotes or angle brackets, or all of *rest*.
fn target(rest: &str) -> &str {
    let Some(open) = rest.find(['"', '<']) else { return rest };
    let inside = &rest[open + 1..];
    // Python takes the first closing quote, and the bracket only without a quote.
    let close = inside.find('"').or_else(|| inside.find('>'));
    &inside[..close.unwrap_or(inside.len())]
}

/// An #if; None where a value is missing, which makes it false.
struct Condition<'a, 'b> {
    rest: &'b str,
    defines: &'b HashMap<&'a str, &'a str>,
    strange: &'b Cell<bool>,
}

impl<'b> Condition<'_, 'b> {
    fn skip(&mut self, token: &str) -> bool {
        self.rest = self.rest.trim_start();
        let found = self.rest.strip_prefix(token);
        self.rest = found.unwrap_or(self.rest);
        found.is_some()
    }

    fn either(&mut self) -> Option<i64> {
        let mut value = self.both()?;
        while self.skip("||") {
            let right = self.both()?;
            value = i64::from(value != 0 || right != 0);
        }
        Some(value)
    }

    fn both(&mut self) -> Option<i64> {
        let mut value = self.compared()?;
        while self.skip("&&") {
            let right = self.compared()?;
            value = i64::from(value != 0 && right != 0);
        }
        Some(value)
    }

    fn compared(&mut self) -> Option<i64> {
        type Holds = fn(&i64, &i64) -> bool;
        const SIGNS: [(&str, Holds); 6] = [
            ("==", i64::eq),
            ("!=", i64::ne),
            (">=", i64::ge),
            ("<=", i64::le),
            (">", i64::gt),
            ("<", i64::lt),
        ];
        let mut value = self.single()?;
        while let Some((_, holds)) = SIGNS.iter().find(|(sign, _)| self.skip(sign)) {
            value = i64::from(holds(&value, &self.single()?));
        }
        Some(value)
    }

    fn single(&mut self) -> Option<i64> {
        if self.skip("!") {
            return Some(i64::from(self.single()? == 0));
        }
        if self.skip("(") {
            let inner = self.either()?;
            self.skip(")");
            return Some(inner);
        }
        let word = self.word();
        if word.is_empty() {
            return None;
        }
        if word == "defined" {
            let bracket = self.skip("(");
            let name = self.word();
            if bracket {
                self.skip(")");
            }
            return Some(i64::from(self.defines.contains_key(name)));
        }
        let number = |text| whole_number(text, self.strange);
        Some(number(word).or_else(|| number(self.defines.get(word)?)).unwrap_or(0))
    }

    fn word(&mut self) -> &'b str {
        let text = self.rest.trim_start();
        let word = first_word(text, self.strange);
        self.rest = &text[word.len()..];
        word
    }
}

/// The words of a preprocessed source: `_FX_TOKEN`.
fn words<'a>(text: &'a str, strange: &Cell<bool>) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let run = |from: usize| {
            rest[from..]
                .find(|letter| !in_word(letter) && letter != '.')
                .map_or(rest.len(), |at| from + at)
        };
        let length = if letter.is_whitespace() {
            rest.len() - rest.trim_start().len()
        } else if rest.starts_with("//") {
            rest.find('\n').map_or(rest.len(), |at| at + 1)
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.find("*/").map_or(rest.len(), |at| at + 4)
        } else {
            let length = match letter {
                '"' => rest[1..].find('"').map_or(rest.len(), |at| at + 2),
                '-' if rest[1..].starts_with(|next: char| next.is_ascii_digit()) => run(1),
                _ if in_word(letter) || letter == '.' => run(0),
                _ => letter.len_utf8(),
            };
            if letter != '"'
                && !(rest[..length].is_ascii()
                    && rest[length..].chars().next().is_none_or(|next| next.is_ascii()))
            {
                strange.set(true);
            }
            found.push(&rest[..length]);
            length
        };
        rest = &rest[length..];
    }
    found
}

/// The material blocks among the *words*.
fn materials(words: &[&str], grammar: &Grammar, found: &mut Effect) {
    let is = |at: usize, word: &str| words.get(at) == Some(&word);
    let mut at = 0;
    while at < words.len() {
        if words[at] != grammar.material || !is(at + 2, "{") {
            at += 1;
            continue;
        }
        let material = words[at + 1];
        at += 3;
        while at < words.len() && words[at] != "}" {
            let head = words[at];
            let entry = |kind: &str, name: &str, fields| Material {
                kind: kind.into(),
                name: name.into(),
                material: material.into(),
                fields,
            };
            if head == ";" {
                at += 1;
            } else if head == grammar.category && at + 1 < words.len() {
                found.entries.push(entry("category", words[at + 1], Vec::new()));
                at += 2;
            } else if (head == grammar.define || grammar.types.contains(&head))
                && at + 1 < words.len()
            {
                let name = words[at + 1];
                let mut fields = Vec::new();
                at += 2;
                if is(at, "{") {
                    at = read_fields(words, at + 1, &mut fields);
                }
                let kind = if head == grammar.define { "define" } else { head };
                found.entries.push(entry(kind, name, fields));
            } else {
                found
                    .problems
                    .push(Problem::Unexpected { material: material.into(), word: head.into() });
                at += 1;
            }
        }
    }
}

fn read_fields(words: &[&str], mut at: usize, fields: &mut Vec<(String, String)>) -> usize {
    while at < words.len() && words[at] != "}" {
        if words[at] == "," {
            at += 1;
            continue;
        }
        let key = words[at];
        at += 1;
        if words.get(at) == Some(&"=") {
            at += 1;
            let mut value = String::new();
            let mut depth = 0;
            while at < words.len() && !(depth == 0 && matches!(words[at], "," | "}")) {
                depth += match words[at] {
                    "(" => 1,
                    ")" => -1,
                    _ => 0,
                };
                value.push_str(words[at]);
                at += 1;
            }
            fields.push((key.into(), value.trim_matches('"').into()));
        }
    }
    at + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(files: &[(&'static str, &'static str)]) -> Option<Effect> {
        let sources = Sources {
            files: files.iter().copied().collect(),
            includes: [(("a.fx", "b.fxh"), "b.fxh"), (("a.fx", "none"), "none")].into(),
        };
        let grammar = Grammar {
            material: "material",
            category: "category",
            define: "define",
            types: vec!["float"],
        };
        read(&["a.fx"], &sources, &grammar).map(|mut all| all.remove(0))
    }

    #[test]
    fn a_material_behind_an_include_and_a_condition() {
        let found = told(&[
            (
                "a.fx",
                "#define A 2 // two\n#include \"b.fxh\"\n#if defined(B) && A >= 2\n\
              material M { category X; float f { min = -1.5, default = color(1, 2) } odd }\n\
              #else\nmaterial N { category Y }\n#endif\n#include <none>",
            ),
            ("b.fxh", "/* #endif\n */#define \\\n B"),
        ])
        .unwrap();
        let kinds: Vec<_> = found.entries.iter().map(|one| (&*one.kind, &*one.name)).collect();
        assert_eq!(kinds, [("category", "X"), ("float", "f")]);
        assert_eq!(
            found.entries[1].fields,
            [("min".into(), "-1.5".into()), ("default".into(), "color(1,2)".into())]
        );
        assert_eq!(
            found.problems,
            [
                Problem::Told("a.fx: #include \"none\" not found".into()),
                Problem::Unexpected { material: "M".into(), word: "odd".into() },
            ]
        );
    }

    #[test]
    fn what_python_may_judge_differently_is_left_to_it() {
        assert!(told(&[("a.fx", "material Mä { }")]).is_none());
        assert!(told(&[("a.fx", "#if 1_0\n#endif")]).is_none());
        assert!(told(&[("a.fx", "#include \"other\"")]).is_none());
        assert!(told(&[("a.fx", "// ä\n\"ä\"")]).is_some());
    }
}
