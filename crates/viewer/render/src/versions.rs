//! The versions of the scene shader, one for each family of materials: the twin of
//! app/gl_shader_versions.py. What only one of them needs stands between `#ifdef GROUND`,
//! `#ifdef WATER`, `#ifdef STONE`, `#ifdef FILM`, `#ifdef PLANET`, `#ifdef BURNT` or `#ifdef FALLS` and
//! `#endif`.
use crate::scene::{Kind, Material};

/// The same texts as in app/gl_viewer.py (tests/test_rust_render.py holds them together).
pub const VERTEX: &str = include_str!("../shaders/scene.vert");
pub const SKINNED_VERTEX: &str = include_str!("../shaders/scene_skinned.vert");
pub const FRAGMENT: &str = include_str!("../shaders/scene.frag");

/// Depth alone: what casts a shadow.
pub const DEPTH_VERTEX: &str = include_str!("../shaders/depth.vert");
pub const SKINNED_DEPTH_VERTEX: &str = include_str!("../shaders/depth_skinned.vert");
pub const DEPTH_FRAGMENT: &str = include_str!("../shaders/depth.frag");

/// Whether the glow by day is read from the blue of the normal map, as the games do it
/// (model_common.fxh, FixBC7GlowArtifacts). app/gl_viewer.py makes a picture of it beforehand,
/// which its shader takes from `u_glow_map`; here the shader is given the other way too.
pub const GLOW_IN_NORMAL: &str = "u_glow_in_normal";
const GLOW: [(&str, &str); 3] = [
    // The mask of a dye comes from the table of materials; water keeps a unit of its own.
    ("#define u_water_detail_normal u_dye_map", "#define u_water_detail_normal u_window_wall"),
    ("uniform int u_has_glow;", "uniform int u_has_glow;\nuniform int u_glow_in_normal;"),
    (
        "if (u_has_normal == 1 && u_material_blend == 1 && u_material_blend_normal == 1) {\n\
         \x20           // Fix",
        "if (u_glow_in_normal == 1 || u_has_normal == 1 && u_material_blend == 1\n\
         \x20           && u_material_blend_normal == 1) {\n            // Fix",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Version {
    Surface, // models, glass, decals and everything flat
    Ground,  // up to four layers and their normals
    Water,   // model_water.fx
    Stone,   // rocks in the landscape's stone
    Film,    // model_frame_cycle.fx
    Planet,  // model_planet_water.fx: the sea of Anno 1800's world map
    Burnt,   // models of Anno 1800 that damage burns holes into (`burnt`)
    Falls,   // a building while it is taken away (`collapse`): no material has it, only that pass
}

impl Version {
    const fn name(self) -> &'static str {
        match self {
            Self::Surface => "SURFACE",
            Self::Ground => "GROUND",
            Self::Water => "WATER",
            Self::Stone => "STONE",
            Self::Film => "FILM",
            Self::Planet => "PLANET",
            Self::Burnt => "BURNT",
            Self::Falls => "FALLS",
        }
    }

    /// The version that draws a material of *kind*.
    pub fn of(kind: Kind, has_splat: bool, stone: bool) -> Self {
        if kind == Kind::Water {
            Self::Water
        } else if stone {
            Self::Stone
        } else if has_splat {
            Self::Ground
        } else {
            Self::Surface
        }
    }
}

pub fn version_of(material: &Material) -> Version {
    if material.is_film {
        return Version::Film;
    }
    if material.is_planet {
        return Version::Planet;
    }
    if material.is_burnt {
        return Version::Burnt;
    }
    Version::of(material.kind, material.has_splat, material.stone)
}

/// The shader *text* with the parts of *version* only. Other `#ifdef`s stay as they are.
pub fn source(text: &str, version: Version) -> String {
    let (mut found, mut inside) = (String::with_capacity(text.len()), None);
    for line in text.split_inclusive('\n') {
        let own = line.strip_suffix('\n').unwrap_or(line);
        match (inside, own) {
            (
                None,
                "#ifdef GROUND" | "#ifdef WATER" | "#ifdef STONE" | "#ifdef FILM" | "#ifdef PLANET"
                | "#ifdef BURNT" | "#ifdef FALLS",
            ) => {
                inside = Some(own.ends_with(version.name()));
            }
            (Some(shown), "#else") => inside = Some(!shown),
            (Some(_), "#endif") => inside = None,
            (Some(false), _) => {}
            _ => found.push_str(line),
        }
    }
    GLOW.iter().fold(found, |own, (from, to)| own.replacen(from, to, 1))
}

/// Where the scene shader knows whether a pixel is there.
const DEPTH_ALONE: &str = "    // @DEPTH_ALONE@";

/// In the games the ground below a picture has a depth, whatever the picture lets through. Here is no other ground than the
/// picture: it stands for it wherever more of it is seen than not, which is ours.
const DEPTH_END: &str = "    if (u_lays_ground == 1) {
        float fade = u_has_alpha_fade == 0 ? 1.0 : texture(u_alpha_fade, uv).g;
        if (c.a * fade < 0.5) discard;
    }
    frag = vec4(0.0);
";

/// The scene shader, writing nothing but its depth.
pub fn depth_source() -> String {
    depth_ending(DEPTH_END)
}

/// The scene shader up to where it knows that a pixel is there, then that *end*.
pub fn depth_ending(end: &str) -> String {
    ended(FRAGMENT, DEPTH_ALONE, end)
}

/// That *text* of a shader with a `main` that ends at the *marker* with *end*. What stands behind a `return` would be
/// built all the same, and what it reads would count as read. `main` is its last function, or the one that calls `drawn`.
pub fn ended(text: &str, marker: &str, end: &str) -> String {
    let before = text.split(marker).next().unwrap_or(text);
    let calls =
        text.split_once("void drawn() {").and_then(|own| own.1.split_once("\nvoid main() {"));
    let after = calls.map_or(String::new(), |own| format!("\nvoid main() {{{}", own.1));
    format!("{before}{end}}}\n{after}")
}

/// That *text* without what stands between the first and the last of the *marks*, as if it were
/// never written.
pub fn without(text: &str, [first, last]: [&str; 2]) -> String {
    let parts =
        text.split_once(first).and_then(|(before, own)| Some((before, own.split_once(last)?.1)));
    parts.map_or_else(|| text.to_owned(), |(before, after)| format!("{before}{after}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "a\n#ifdef WATER\nb\n#else\nc\n#endif\n#ifdef GROUND\nd\n#endif\ne\n";

    #[test]
    fn a_shader_can_end_before_its_end() {
        let text = "void main() {\n    a();\n    // here\n    b();\n}\n";
        assert_eq!(
            ended(text, "    // here", "    c();\n"),
            "void main() {\n    a();\n    c();\n}\n"
        );
        // One with holes that are cut last keeps the `main` that cuts them.
        let text = "void drawn() {\n    a();\n    // here\n    b();\n}\n\nvoid main() {\n    drawn();\n}\n";
        assert_eq!(
            ended(text, "    // here", "    c();\n"),
            "void drawn() {\n    a();\n    c();\n}\n\nvoid main() {\n    drawn();\n}\n"
        );
        // The markers stand once, in no block of their own; `main` is the last function.
        assert_eq!(FRAGMENT.matches(DEPTH_ALONE).count(), 1);
        for text in [
            depth_source(),
            crate::corner_shade::normals_source(),
            crate::corner_shade::moving_source(),
            crate::corner_shade::first_faces_source(),
        ] {
            assert_eq!(text.matches('{').count(), text.matches('}').count());
            let count = |own: &str| text.lines().filter(|line| line.starts_with(own)).count();
            assert_eq!(count("#if"), count("#endif"));
            assert!(text.len() < FRAGMENT.len());
        }
    }

    #[test]
    fn a_part_of_a_shader_can_be_left_out() {
        assert_eq!(without("a < b > c", ["<", ">"]), "a  c");
        assert_eq!(without("a < b", ["<", ">"]), "a < b");
    }

    #[test]
    fn each_version_has_its_own_parts() {
        assert_eq!(source(TEXT, Version::Water), "a\nb\ne\n");
        assert_eq!(source(TEXT, Version::Ground), "a\nc\nd\ne\n");
        assert_eq!(source(TEXT, Version::Surface), "a\nc\ne\n");
    }

    #[test]
    fn the_shader_can_read_the_glow_from_the_normal_map() {
        assert!(GLOW.iter().all(|(from, _)| FRAGMENT.matches(from).count() == 1));
        let own = source(FRAGMENT, Version::Surface);
        assert_eq!(own.matches(GLOW_IN_NORMAL).count(), 2);
    }

    #[test]
    fn the_first_that_fits_draws_a_material() {
        assert_eq!(Version::of(Kind::Water, true, true), Version::Water);
        assert_eq!(Version::of(Kind::Model, true, true), Version::Stone);
        assert_eq!(Version::of(Kind::Decal, true, false), Version::Ground);
    }
}
