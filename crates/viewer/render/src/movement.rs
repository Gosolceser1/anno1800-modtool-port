//! How far each surface moved since the picture before: the vertex shader of the scene places every corner twice, with
//! the settings of now and with those of then.
use crate::gl::*;
use crate::matrix::Matrix;
use crate::scene::{Settings, Value};

pub const FRAGMENT: &str = include_str!("../shaders/movement.frag");
/// Units that every other pass sets anew before it reads them.
pub const THEN_BONES: u32 = 60;
pub const THEN_PIECES: u32 = 61;
pub const SEEN: u32 = 62;

/// Settings of a picture that move corners. NOT HERE: cloth, whose corners the processor moves.
const CHANGING: [&str; 10] = [
    "u_wind_time",
    "u_wind_way",
    "u_wind",
    "u_wave_count",
    "u_waves",
    "u_flap_count",
    "u_flaps",
    "u_flap_storm",
    "u_pieces_apart",
    "u_floor",
];
const PICTURES: [&str; 2] = ["u_bone_tex", "u_piece_moves"];

/// The name of a setting in a line that declares one, without how many there are of it.
fn declared(line: &str) -> Option<&str> {
    let name = line.strip_prefix("uniform ")?.split_whitespace().nth(1)?;
    name.split([';', '[']).next()
}

/// A global number with what it begins with: `vec3 g_wind = vec3(0.0);`.
fn begins(line: &str) -> Option<&str> {
    let (kind, rest) = line.split_once(" g_")?;
    let is_kind = !kind.is_empty() && kind.chars().all(|own| own.is_ascii_alphanumeric());
    let ends = rest.find(';')?;
    (is_kind && rest[..ends].contains('=')).then(|| &line[kind.len() + 1..kind.len() + 4 + ends])
}

/// *line* with each of `CHANGING` read as it is now or as it was then.
fn chosen(line: &str) -> String {
    let is_word = |own: char| own.is_ascii_alphanumeric() || own == '_';
    let (mut found, mut left) = (String::new(), line);
    while let Some(at) = left.find("u_") {
        let (before, rest) = left.split_at(at);
        found.push_str(before);
        let mut ends = rest.find(|own| !is_word(own)).unwrap_or(rest.len());
        let name = &rest[..ends];
        if CHANGING.contains(&name) && !before.ends_with(is_word) {
            if rest[ends..].starts_with('[') {
                ends += rest[ends..].find(']').map_or(0, |own| own + 1);
            }
            let own = &rest[..ends];
            found.push_str(&format!("(g_then ? then_{own} : {own})"));
        } else {
            found.push_str(name);
        }
        left = &rest[ends..];
    }
    found + left
}

/// The vertex shader *text* of the scene, which gives v_then too.
pub fn vertex(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace("void main()", "void placed()");
    let (mut found, mut again, mut knows) = (String::new(), String::new(), false);
    for line in text.lines() {
        if !knows && line.starts_with("layout(") {
            found.push_str("bool g_then = false;\n");
            knows = true;
        }
        if let Some(name) = declared(line) {
            found.push_str(line);
            found.push('\n');
            if CHANGING.contains(&name) || PICTURES.contains(&name) {
                found.push_str(&line.replacen(name, &format!("then_{name}"), 1));
                found.push('\n');
            }
            if PICTURES.contains(&name) {
                found.push_str(&format!(
                    "vec4 {name}_at(ivec2 at, int level) {{ return g_then ? \
                     texelFetch(then_{name}, at, level) : texelFetch({name}, at, level); }}\n"
                ));
            }
            continue;
        }
        let mut line = line.to_owned();
        for name in PICTURES {
            line = line.replace(&format!("texelFetch({name}, "), &format!("{name}_at("));
        }
        if let Some(own) = begins(&line) {
            again.push_str(&format!(" {own}"));
        }
        found.push_str(&chosen(&line));
        found.push('\n');
    }
    found
        + "out vec3 v_then;\nvoid main() {\n    g_then = true;\n    placed();\n    v_then = v_world;\n    \
           g_then = false;\n   "
        + &again
        + "\n    placed();\n}\n"
}

/// Those of the *settings* that move corners, by the names that they have in the next picture.
pub fn then(settings: &Settings) -> Settings {
    let own = settings.iter().filter(|own| CHANGING.contains(&own.0.as_str()));
    let mut found: Settings =
        own.map(|(name, value)| (format!("then_{name}"), value.clone())).collect();
    // One that is told twice counts as it was told last.
    let mut known = std::collections::HashSet::new();
    found.reverse();
    found.retain(|own| known.insert(own.0.clone()));
    found.reverse();
    found
}

/// The settings *now* of a picture with those of *then*, and the *ways* to the screen, both without a shift.
pub fn settings(now: &Settings, then: Settings, ways: &[Matrix; 2]) -> Settings {
    let mut found = now.clone();
    found.extend(then);
    found.extend(units());
    for (name, own) in ["u_to_now", "u_to_then"].into_iter().zip(ways) {
        found.push((name.into(), Value::Matrices4(own.iter().map(|&own| own as f32).collect())));
    }
    found
}

/// The units of the pictures.
fn units() -> Settings {
    let own = [
        ("then_u_bone_tex", THEN_BONES),
        ("then_u_piece_moves", THEN_PIECES),
        ("u_seen_depth", SEEN),
    ];
    own.map(|(name, unit)| (name.into(), Value::Ints(1, vec![unit as i32]))).into()
}

pub fn bind(gl: &Gl, unit: u32, texture: u32) {
    gl.glActiveTexture(TEXTURE0 + unit);
    gl.glBindTexture(TEXTURE_2D, texture);
    gl.glActiveTexture(TEXTURE0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::{SKINNED_VERTEX, VERTEX};

    #[test]
    fn a_corner_is_placed_twice() {
        let own = vertex(
            "#version 330 core\nlayout(location = 0) in vec3 a;\nuniform vec4 u_waves[4]; // x\n\
             uniform sampler2D u_piece_moves;\nvec3 g_wind = vec3(0.0); // y\nvoid main() {\n\
             v = u_waves[at] * texelFetch(u_piece_moves, b, 0) + u_wind_noise;\n}\n",
        );
        assert!(own.contains("uniform vec4 then_u_waves[4]; // x\n"));
        assert!(own.contains(
            "v = (g_then ? then_u_waves[at] : u_waves[at]) * u_piece_moves_at(b, 0) + u_wind_noise;"
        ));
        assert!(own.contains("g_then = false;\n    g_wind = vec3(0.0);\n    placed();"));
    }

    #[test]
    fn every_setting_is_in_the_shaders_of_the_scene() {
        for text in [VERTEX, SKINNED_VERTEX] {
            let own = vertex(text);
            for name in CHANGING.iter().chain(PICTURES.iter().filter(|_| text == SKINNED_VERTEX)) {
                assert!(own.contains(&format!(" then_{name}")), "{name}");
            }
        }
    }
}
