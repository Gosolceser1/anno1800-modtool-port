//! A shader that uses a name before it is there fails on the card alone, where no test of ours
//! looks. Here the texts are read as far as that takes: each version of the scene shader, and each
//! file that is a shader by itself.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::corner_shade::{moving_source, normals_source};
use crate::versions::*;

fn is_name(own: char) -> bool {
    own.is_ascii_alphanumeric() || own == '_'
}

/// The text without what is only a remark, each line still where it was.
fn bare(text: &str) -> String {
    let (mut left, mut found) = (text, String::with_capacity(text.len()));
    while let Some(at) = left.find("/*") {
        found.push_str(&left[..at]);
        let end = left[at..].find("*/").map_or(left.len(), |own| at + own + 2);
        found.extend(left[at..end].chars().filter(|&own| own == '\n'));
        left = &left[end..];
    }
    found.push_str(left);
    found.lines().map(|own| own.split("//").next().unwrap_or("").to_owned() + "\n").collect()
}

/// The words of a line; those behind a point are parts of something and no names.
fn words(line: &str) -> impl Iterator<Item = &str> {
    let parts = line.split(|own: char| !is_name(own));
    parts.filter(|own| own.starts_with(|own: char| own.is_ascii_alphabetic() || own == '_')).filter(
        move |own| {
            let at = own.as_ptr() as usize - line.as_ptr() as usize;
            !line[..at].ends_with('.')
        },
    )
}

/// What a line that begins at the edge gives a name to.
fn names(line: &str) -> Vec<&str> {
    if !line.starts_with(|own: char| own.is_ascii_alphabetic() || own == '#') {
        return Vec::new();
    }
    if let Some(own) = line.strip_prefix("#define ") {
        return words(own).take(1).collect();
    }
    if line.starts_with('#') || line.starts_with("struct ") || line.starts_with("precision ") {
        return Vec::new();
    }
    if let Some((_, own)) =
        line.split_once('{').filter(|own| own.0.contains(" uniform ") && own.1.contains(';'))
    {
        return names(own.trim_start()); // a block in one line
    }
    let head = line.split(['=', '{', '(']).next().unwrap_or("");
    let head = if head.trim_end() == "layout" {
        line.split_once(')').map_or("", |own| own.1).split(['=', '{', '(']).next().unwrap_or("")
    } else {
        head
    };
    // Several of a kind may share a line: `uniform float a, b;`.
    head.split(',').filter_map(|own| words(own.split('[').next().unwrap_or("")).last()).collect()
}

/// The names that *text* uses before it has them, of all that *known* ones; and what it names twice.
fn faults(text: &str, known: &HashSet<String>) -> Vec<String> {
    let text = bare(text);
    let (mut there, mut found) = (HashMap::<&str, usize>::new(), Vec::new());
    let mut in_block = false;
    for (number, line) in text.lines().enumerate() {
        // The parts of a block of numbers have names of the whole shader.
        in_block &= !line.starts_with('}');
        let own = if in_block { names(line.trim_start()) } else { names(line) };
        in_block |= line.contains("uniform ") && line.trim_end().ends_with('{');
        for own in own {
            let before = there.insert(own, number);
            if before.is_some() && line.starts_with("uniform ") {
                found.push(format!("line {}: {own} is there twice", number + 1));
            }
        }
        if line.starts_with('#') {
            continue; // what stands there counts where the name is used
        }
        for own in words(line).filter(|own| !there.contains_key(own) && known.contains(*own)) {
            found.push(format!("line {}: {own} is not there", number + 1));
        }
    }
    found
}

/// All names of these texts that begin as only names of the whole shader do.
fn known<'a>(texts: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut found = HashSet::new();
    for text in texts {
        let text = bare(text);
        let all = text.lines().filter(|own| !own.starts_with('#')).flat_map(names);
        found.extend(all.filter(|own| own.contains('_')).map(str::to_owned));
        let used = text.lines().flat_map(words);
        found.extend(used.filter(|own| own.starts_with("u_")).map(str::to_owned));
    }
    found
}

#[test]
fn every_version_of_the_scene_has_the_names_it_uses() {
    let [normals, moving, depth] = [normals_source(), moving_source(), depth_source()];
    let faces = crate::corner_shade::first_faces_source();
    let made = [("normals", &normals), ("moving", &moving), ("depth", &depth), ("faces", &faces)];
    let made = made.map(|(what, text)| (what, text.as_str()));
    for (what, text) in made.into_iter().chain([("light", FRAGMENT)]) {
        let all = known([text]);
        for own in
            [Version::Surface, Version::Ground, Version::Water, Version::Stone, Version::Film]
        {
            let found = faults(&source(text, own), &all);
            // The functions of the rocks come from the game's own file.
            let found: Vec<_> = found.iter().filter(|own| !own.contains("stone_")).collect();
            assert!(found.is_empty(), "{what}, {own:?}: {found:#?}");
        }
    }
}

#[test]
fn every_shader_that_is_a_file_has_the_names_it_uses() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let mut many = 0;
    for file in std::fs::read_dir(folder).unwrap().map(|own| own.unwrap().path()) {
        if file.extension().is_some_and(|own| own == "glsl") {
            continue; // a part of others
        }
        let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        if !text.starts_with("#version") || text.contains('@') || text.contains("#ifdef WATER") {
            continue; // the program puts something into it
        }
        let found = faults(&text, &known([&text[..]]));
        assert!(found.is_empty(), "{}: {found:#?}", file.display());
        many += 1;
    }
    assert!(many > 10, "only {many} shaders were read");
}

#[test]
fn a_name_in_the_wrong_part_is_found() {
    let text = "uniform float u_a;\n#ifdef WATER\nuniform int u_b;\n#endif\nvoid main() {\n    \
                float c = u_a * u_b;\n}\n";
    let all = known([text]);
    assert!(faults(&source(text, Version::Water), &all).is_empty());
    assert_eq!(faults(&source(text, Version::Surface), &all).len(), 1);
}
