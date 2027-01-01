//! Which of Anno 117's materials are drawn into its shared surface pictures: the twin of app/gbuffer_effects_117.py.
//!
//! The game first draws the scene's surfaces (normal, colour, gloss) and lights them afterwards in one go; in between
//! ambient_ssao.fx reads the depth and the normals. A material takes part when its effect has a "Deferred" technique
//! with a shader in it. That shader either fills the picture or blends into it (PackGBufferAlphaBlend: decals and
//! streets).
use std::collections::{HashMap, HashSet};

use crate::shaders::included;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Fills,
    Blends,
}

/// How the effect *name* gets into the pictures; None: it does not. *codes*: the sources without their remarks, by
/// their names without folders.
pub(crate) fn way(name: &str, codes: &HashMap<&str, &str>) -> Option<Way> {
    let mut text = String::new();
    whole(name, codes, &mut HashSet::new(), &mut text);
    let techniques = text.match_indices("technique").filter_map(|(at, own)| {
        let is_word = !text[..at].ends_with(is_name);
        let rest = text[at + own.len()..].strip_prefix(char::is_whitespace)?;
        let start = text.len() - rest.trim_start().len();
        let title = word(&text[start..]);
        let open = start + title.len() + blanks(&text[start + title.len()..]);
        (is_word && title.ends_with("Deferred") && text[open..].starts_with('{'))
            .then(|| block(&text, open))
    });
    let shader = techniques.filter_map(shader).next()?;
    Some(if blends(&text, shader, &mut HashSet::new()) { Way::Blends } else { Way::Fills })
}

fn is_name(own: char) -> bool {
    own.is_ascii_alphanumeric() || own == '_'
}

fn word(text: &str) -> &str {
    &text[..text.find(|own| !is_name(own)).unwrap_or(text.len())]
}

fn blanks(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

/// The pixel shader that a technique sets.
fn shader(technique: &str) -> Option<&str> {
    let (_, rest) = technique.split_once("SetPixelShader")?;
    Some(word(rest.trim_start().strip_prefix('(')?.trim_start())).filter(|own| !own.is_empty())
}

/// The braces that open at *start*, with what is in them.
fn block(text: &str, start: usize) -> &str {
    let mut deep = 0;
    for (at, own) in text[start..].char_indices() {
        match own {
            '{' => deep += 1,
            '}' => deep -= 1,
            _ => {}
        }
        if deep == 0 {
            return &text[start..=start + at];
        }
    }
    &text[start..]
}

/// Whether the function *name*, or one that it calls, packs for blending.
fn blends<'a>(text: &'a str, name: &'a str, seen: &mut HashSet<&'a str>) -> bool {
    if !seen.insert(name) {
        return false;
    }
    if name.contains("AlphaBlend") {
        return true;
    }
    let Some(body) = body(text, name) else { return false };
    let called = body.char_indices().filter_map(|(at, _)| {
        let own = word(&body[at..]);
        let is_whole =
            !body[..at].ends_with(is_name) && body[at + own.len()..].trim_start().starts_with('(');
        let is_one = own.starts_with("PackGBuffer") || own.starts_with("ps") && own.len() > 2;
        (is_whole && is_one).then_some(own)
    });
    called.collect::<Vec<_>>().into_iter().any(|own| blends(text, own, seen))
}

/// The body of the function *name*.
fn body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.match_indices(name).find_map(|(at, _)| {
        let end = at + name.len();
        let open = end + blanks(&text[end..]);
        if text[..at].ends_with(is_name) || !text[open..].starts_with('(') {
            return None;
        }
        // A call ends with a semicolon before a brace opens.
        let brace = open + text[open..].find([';', '{', '}'])?;
        (text[brace..].starts_with('{') && text[open..brace].contains(')'))
            .then(|| block(text, brace))
    })
}

/// The source *name* and those that it includes, one after the other.
fn whole(name: &str, codes: &HashMap<&str, &str>, seen: &mut HashSet<String>, into: &mut String) {
    let name = name.to_lowercase();
    let Some(code) = codes.get(name.as_str()).filter(|_| !seen.contains(&name)) else { return };
    seen.insert(name);
    into.push_str(code);
    into.push('\n');
    included(code).for_each(|own| whole(own, codes, seen, into));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_technique_says_whether_it_fills_or_blends() {
        let common = "void PackGBufferAlphaBlend(int a) { } void PackGBuffer(int a) { }";
        let fills = "#include \"../include/common.fxh\"\nvoid psOwn(int a) : X { PackGBuffer(a); }\n\
                     technique Light { SetPixelShader(psNo()); }\ntechnique GeometryDeferred { SetPixelShader( psOwn() ); }";
        let blends = fills
            .replace("{ PackGBuffer(", "{ if (a) { PackGBufferAlphaBlend(")
            .replace("(a); }", "(a); } }");
        let lit = "technique Light { SetPixelShader(psNo()); }";
        let codes = HashMap::from([
            ("common.fxh", common),
            ("a.fx", fills),
            ("b.fx", &blends),
            ("c.fx", lit),
        ]);
        assert_eq!(way("a.fx", &codes), Some(Way::Fills));
        assert_eq!(way("b.fx", &codes), Some(Way::Blends));
        assert_eq!(way("c.fx", &codes), None);
        assert_eq!(way("d.fx", &codes), None);
    }

    #[test]
    #[ignore = "needs the installed game: ANNO_GAME"]
    fn tell_all() {
        let game =
            crate::game::Game::open(std::path::Path::new(&std::env::var("ANNO_GAME").unwrap()))
                .unwrap();
        let mut names: Vec<_> = game.names().filter(|name| name.ends_with(".fx")).collect();
        names.sort_unstable();
        names.iter().for_each(|name| println!("WAY {name} {:?}", game.shaders().corners(name)));
    }
}
