//! The games' own shader text for the shade in corners (data/shaders/fx/ambient_ssao.fx), respelled
//! for OpenGL: the twin of app/ssao_glsl.py. No formula is written here, only other names for types
//! and for what reads a picture. The game cuts the picture into 16 slices of a quarter of its size
//! and puts them together again; here one pass works out each pixel with the numbers of its slice,
//! which gives the same. The game counts rows from the top, OpenGL from the bottom.
use anno_files::game::{Game, Which};

const EFFECT: &str = "data/shaders/fx/ambient_ssao.fx";
const CONSTANTS: &str = "data/shaders/include/constants_ssao.fxh";
const FUNCTIONS: &str = "data/shaders/include/functions.fxh";
const DEFINES: &str = "data/shaders/include/defines.fxh";

const COMMON: &str = include_str!("../shaders/occlusion_common.glsl");
const ONLY_117: &str = include_str!("../shaders/occlusion_117.glsl");
const ONLY_1800: &str = include_str!("../shaders/occlusion_1800.glsl");

/// The steps, in their order.
pub const STEPS: [&str; 5] =
    ["csLinearizeDepth", "csAOCompute", "csAOReInterleave", "csAOBlurX", "csAOBlurY"];
/// The one behind them that makes a smaller shade full again, and what is defined then.
pub const ENLARGE: &str = "csAOUpsample";
pub const IS_SMALLER: &str = "SSAO_USE_DOWNSAMPLING";

type Words<'a> = Vec<&'a str>;

/// What a text consists of, blanks too, without its remarks: put together it is the text.
fn words(text: &str) -> Words<'_> {
    let (mut found, mut left) = (Vec::new(), text);
    while let Some(first) = left.chars().next() {
        let until = |own: &dyn Fn(char) -> bool| left.find(|at| !own(at)).unwrap_or(left.len());
        let is_name = |own: char| own.is_ascii_alphanumeric() || own == '_';
        let taken = if left.starts_with("//") {
            left.find('\n').unwrap_or(left.len())
        } else if left.starts_with("/*") {
            left.find("*/").map_or(left.len(), |end| end + 2)
        } else if first.is_ascii_digit() {
            until(&|own| is_name(own) || own == '.')
        } else if is_name(first) {
            until(&is_name)
        } else if first == '\n' {
            1
        } else if first.is_whitespace() {
            until(&|own| own.is_whitespace() && own != '\n')
        } else {
            first.len_utf8()
        };
        let own = &left[..taken];
        if !own.starts_with("//") && !own.starts_with("/*") {
            found.push(own);
        }
        left = &left[taken..];
    }
    found
}

fn is_blank(word: &str) -> bool {
    word.trim().is_empty()
}

/// Where the next word is, from *at* on, that is no blank.
fn next(words: &[&str], at: usize) -> usize {
    (at..words.len()).find(|&own| !is_blank(words[own])).unwrap_or(words.len())
}

/// Behind the bracket that closes the one at *at*.
fn closed(words: &[&str], at: usize) -> Option<usize> {
    let mut deep = 0;
    for (own, word) in words.iter().enumerate().skip(at) {
        match *word {
            "(" | "[" | "{" => deep += 1,
            ")" | "]" | "}" => deep -= 1,
            _ => {}
        }
        if deep == 0 {
            return Some(own + 1);
        }
    }
    None
}

/// The function *name* whose arguments are called *own*; empty: any. From its type to its end.
fn function<'a>(words: &[&'a str], name: &str, own: &[&str]) -> Option<Words<'a>> {
    (2..words.len()).find_map(|at| {
        let open = next(words, at + 1);
        if words[at] != name || words.get(open) != Some(&"(") {
            return None;
        }
        let end = closed(words, open)?;
        let body = next(words, end);
        if words.get(body) != Some(&"{") {
            return None;
        }
        let named = |last: usize| (open..last).rev().map(|at| words[at]).find(|own| !is_blank(own));
        let commas = (open..end).filter(|&at| words[at] == ",").chain([end - 1]);
        let names: Vec<&str> = commas.filter_map(named).collect();
        let is_it = own.is_empty() || names == own;
        // Its type is the word before its name.
        let kind = (0..at).rev().find(|&own| !is_blank(words[own]))?;
        is_it.then(|| Some(words[kind..closed(words, body)?].to_vec()))?
    })
}

/// The arguments between the brackets of *words*.
fn arguments(words: &[&str]) -> Vec<String> {
    let (mut found, mut deep) = (vec![String::new()], 0);
    for &word in words {
        match word {
            "(" | "[" | "{" => deep += 1,
            ")" | "]" | "}" => deep -= 1,
            "," if deep == 0 => {
                found.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = found.last_mut() {
            last.push_str(word);
        }
    }
    found.into_iter().map(|own| own.trim().to_owned()).collect()
}

/// What the numbers of a texel of *picture* are for the text, which HLSL cuts by itself.
fn cut(which: Which, picture: &str) -> &'static str {
    match (which, picture) {
        (Which::Anno117, "cAOTex") | (Which::Anno1800, "cLinearDepthTex") => ".r",
        (Which::Anno117, "cSceneNormalsBuffer") => ".xyz",
        (Which::Anno1800, "cAOZTex") => ".xy",
        _ => "",
    }
}

/// The call of *name* with those arguments, as OpenGL has it; None: it stays.
fn call(which: Which, name: &str, own: &[String]) -> Option<String> {
    let samples = |how: &str| match how {
        "cPointClampSampler" => Some("nearest"),
        "cLinearClampSampler" => Some("smooth_read"),
        _ => None,
    };
    Some(match (name, own) {
        ("SAMPLETEXTURE2D_LOD", [picture, how, at, _lod]) => {
            format!("{}({picture}, {at}){}", samples(how)?, cut(which, picture))
        }
        ("TEXELFETCH2D", [picture, at, _lod]) => {
            format!("one_texel({picture}, vec2({at})){}", cut(which, picture))
        }
        ("SAMPLETEXTURE2DARRAY_LOD", [picture, _how, at, slice, _lod]) => {
            format!("slice_nearest({picture}, {at}, {slice}).r")
        }
        ("TEXELFETCH2DARRAY", [picture, at, slice, _lod]) => {
            format!("slice_texel({picture}, ivec2({at}), int({slice})).r")
        }
        _ => return None,
    })
}

/// The numbers between ARRAY_BEGIN(name, kind, count) and ARRAY_END at *at* as GLSL has them, and what follows it.
fn list(which: Which, words: &[&str], at: usize) -> Option<(String, usize)> {
    let end = match words[at] {
        "ARRAY_BEGIN" => "ARRAY_END",
        "CONST_ARRAY_BEGIN" => "CONST_ARRAY_END",
        _ => return None,
    };
    let open = next(words, at + 1);
    let inside = closed(words, open)?;
    let end = (inside..words.len()).find(|&own| words[own] == end)?;
    let [name, kind, count] = &arguments(&words[open + 1..inside - 1])[..] else { return None };
    let mut own = arguments(&words[inside..end]);
    own.retain(|own| !own.is_empty()); // a comma stands behind the last one
    let own: Vec<String> =
        own.iter().map(|own| format!("{kind}({})", respelled(which, &self::words(own)))).collect();
    Some((format!("{kind} {name}[{count}] = {kind}[{count}]({})", own.join(", ")), end + 1))
}

/// The spellings that GLSL does not know.
fn respelled(which: Which, words: &[&str]) -> String {
    let (mut found, mut at) = (String::new(), 0);
    while at < words.len() {
        let word = words[at];
        let after = next(words, at + 1);
        let follows = words.get(after).copied().unwrap_or("");
        if follows == "("
            && let Some(end) = closed(words, after)
            && let Some(own) = call(which, word, &arguments(&words[after + 1..end - 1]))
        {
            // Calls stand in calls nowhere in these texts.
            found.push_str(&own);
            at = end;
        } else if let Some((own, end)) = list(which, words, at) {
            found.push_str(&own);
            at = end;
        } else if word == "bool"
            && let Some(end) = (after..words.len()).find(|&own| words[own] == ";")
            && let Some(is) = (after..end).find(|&own| words[own] == "=")
        {
            // A number is not yet true or false in GLSL.
            let value = respelled(which, &words[is + 1..end]);
            found.push_str(&format!("bool {follows} = bool({})", value.trim()));
            at = end;
        } else if word == "const" {
            at = after; // GLSL wants numbers there that are known before it runs
        } else if word == ":" && follows == "SV_DispatchThreadID" {
            at = after + 1;
        } else if word.starts_with("cOut") && follows == "[" {
            found.push_str("frag");
            at = closed(words, after).unwrap_or(words.len());
        } else if word == "cCameraBuffer" && follows == "[" {
            let dot = next(words, closed(words, after).unwrap_or(words.len()));
            found.push_str("camera_");
            at = next(words, dot + 1);
        } else if word == "&" && follows.starts_with(|own: char| own.is_ascii_digit()) {
            found.push_str(&format!("& {follows}u"));
            at = after + 1;
        } else if word == "(" && follows == "float" {
            let close = next(words, after + 1);
            let value = next(words, close + 1);
            if words.get(close) == Some(&")") && value < words.len() {
                found.push_str(&format!("float({})", words[value]));
                at = value + 1;
            } else {
                found.push('(');
                at += 1;
            }
        } else {
            found.push_str(word);
            at += 1;
        }
    }
    found
}

/// The effect without its includes, compute shaders and techniques: what those call.
fn helpers<'a>(effect: &[&'a str]) -> Option<Words<'a>> {
    let (mut found, mut at) = (Vec::new(), 0);
    while at < effect.len() {
        let after = next(effect, at + 1);
        match (effect[at], effect.get(after)) {
            ("technique", _) => break,
            ("#", Some(&"include")) => {
                at = (at..effect.len()).find(|&own| effect[own] == "\n")?;
            }
            // [numthreads(..)] and the whole function behind it
            ("[", Some(&"numthreads")) => {
                let body = (at..effect.len()).find(|&own| effect[own] == "{")?;
                at = closed(effect, body)?;
            }
            (word, _) => {
                found.push(word);
                at += 1;
            }
        }
    }
    Some(found)
}

/// Kind and name of what is in the buffer *name*.
fn fields(words: &[&str], name: &str) -> Vec<(&'static str, String)> {
    let solid: Vec<&str> = words.iter().filter(|own| !is_blank(own)).copied().collect();
    let Some(at) = solid.windows(3).position(|own| own == ["cbuffer", name, "{"]) else {
        return Vec::new();
    };
    let inside = solid[at + 3..].split(|&own| own == "}").next().unwrap_or(&[]);
    let one = |own: &[&str]| {
        let [kind, name] = own else { return None };
        let kind = match *kind {
            "float" => "float",
            "float2" => "vec2",
            "float4" => "vec4",
            _ => return None,
        };
        Some((kind, (*name).to_owned()))
    };
    inside.split(|&own| own == ";").filter_map(one).collect()
}

/// Pi as the game has it.
fn pi(defines: &[&str]) -> Option<String> {
    let solid: Vec<&str> = defines.iter().filter(|own| !is_blank(own)).copied().collect();
    let found = solid.windows(4).find(|own| own[..3] == ["#", "define", "PI"])?;
    Some(found[3].trim_end_matches('f').to_owned())
}

/// What a step writes.
fn gives(which: Which, step: &str) -> &'static str {
    match (which, step) {
        (Which::Anno117, "csLinearizeDepth") => "vec4",
        (Which::Anno1800, "csAOReInterleave" | "csAOBlurX" | "csAOBlurY") => "vec2",
        _ => "float",
    }
}

/// The fragment shaders of the `STEPS`, and that of `ENLARGE` if the shade is smaller; *defines*:
/// what the game's code defines for them. Err: what was not found.
pub fn sources(game: &Game, defines: &[(&str, u32)]) -> Result<Vec<String>, String> {
    let which = game.which;
    let text =
        |name: &str| Ok::<_, String>(String::from_utf8_lossy(&game.bytes(name)?).into_owned());
    let [effect, constants, functions, all] =
        [text(EFFECT)?, text(CONSTANTS)?, text(FUNCTIONS)?, text(DEFINES)?];
    let [effect, constants, functions, all] =
        [&effect, &constants, &functions, &all].map(|own| words(own));
    let pi = pi(&all).ok_or("PI in the shaders")?;
    let borrowed: &[(&str, &[&str])] = match which {
        Which::Anno1800 => &[("RotateVec2D", &[])],
        Which::Anno117 => &[
            ("RotateVec2D", &[]),
            ("DepthToViewZInf", &["near", "depth"]),
            ("LinearStep", &["min", "max", "x"]),
        ],
    };
    let mut before = format!("#version 400 core\n#define PI {pi}\n");
    for (name, value) in defines {
        before.push_str(&format!("#define {name} {value}\n"));
    }
    before.push_str(COMMON);
    before.push_str(if which == Which::Anno117 { ONLY_117 } else { ONLY_1800 });
    for (buffer, how) in [("cbSSAOGlobal", "uniform "), ("cbSSAOPerDraw", "")] {
        let own = fields(&constants, buffer);
        if own.is_empty() {
            return Err(format!("{buffer} in {CONSTANTS}"));
        }
        own.iter().for_each(|(kind, name)| before.push_str(&format!("{how}{kind} {name};\n")));
    }
    let mut shared = String::new();
    for (name, own) in borrowed {
        let own =
            function(&functions, name, own).ok_or_else(|| format!("{name} in {FUNCTIONS}"))?;
        shared.push_str(&respelled(which, &own));
        shared.push('\n');
    }
    let helpers = helpers(&effect).ok_or_else(|| format!("the functions of {EFFECT}"))?;
    shared.push_str(&respelled(which, &helpers));
    let last = defines.iter().any(|own| own.0 == IS_SMALLER).then_some(ENLARGE);
    let mut found = Vec::new();
    for step in STEPS.into_iter().chain(last) {
        let main = function(&effect, step, &[]).ok_or_else(|| format!("{step} in {EFFECT}"))?;
        let (slice, quarter) =
            if step == "csAOCompute" { ("    in_slice(pixel);\n", " >> 2") } else { ("", "") };
        found.push(format!(
            "{before}layout(location = 0) out {} frag;\nvoid in_slice(ivec2 pixel) {{\n    int slice = \
             (pixel.x & 3) + (pixel.y & 3) * 4;\n    cJitter = u_jitter[slice];\n    cOffset = \
             vec2(float(pixel.x & 3) + 0.5, float(pixel.y & 3) + 0.5);\n    cSliceIndex = \
             float(slice);\n}}\n{shared}\n{}\nvoid main() {{\n    ivec2 pixel = \
             ivec2(int(gl_FragCoord.x), u_size.y - 1 - int(gl_FragCoord.y));\n{slice}    \
             {step}(uvec3(uvec2(pixel{quarter}), 0u));\n}}\n",
            gives(which, step),
            respelled(which, &main)
        ));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(which: Which, text: &str) -> String {
        respelled(which, &words(text))
    }

    /// Writes what Python's shaders are compared with: ANNO_GAME, ANNO_INTO.
    #[test]
    #[ignore = "needs an installed game"]
    fn write_all() {
        let folder = std::env::var("ANNO_GAME").unwrap();
        let game = Game::open(std::path::Path::new(&folder)).unwrap();
        let numbers = anno_files::occlusion::read(&game).unwrap();
        let into = std::env::var("ANNO_INTO").unwrap();
        let texts = sources(&game, &crate::corner_shade::defines(&numbers)).unwrap();
        for (name, text) in STEPS.iter().chain([&ENLARGE]).zip(texts) {
            std::fs::write(format!("{into}_{name}"), text).unwrap();
        }
        let constants = numbers.constants([1600.0, 900.0], [1.3, 2.4], [0.5, 900.0]);
        let rule = anno_files::occlusion::Rule::read(&game).unwrap();
        std::fs::write(format!("{into}_numbers"), format!("{numbers:?}\n{constants:?}\n{rule:?}"))
            .unwrap();
    }

    #[test]
    fn pictures_are_read_with_other_names() {
        let own =
            "const float2 a = SAMPLETEXTURE2D_LOD(cAOTex, cPointClampSampler, r * d + c.UV, 0);";
        assert_eq!(told(Which::Anno117, own), "float2 a = nearest(cAOTex, r * d + c.UV).r;");
        let own = "TEXELFETCH2D(cLinearDepthTex, at, 0)";
        assert_eq!(told(Which::Anno1800, own), "one_texel(cLinearDepthTex, vec2(at)).r");
        assert_eq!(told(Which::Anno117, own), "one_texel(cLinearDepthTex, vec2(at))");
    }

    #[test]
    fn what_a_step_writes_is_the_color() {
        let own = "cOutTex[uint3(dtID.xy, 0)] = p & 3; // no";
        assert_eq!(told(Which::Anno1800, own), "frag = p & 3u; ");
        assert_eq!(told(Which::Anno117, "cCameraBuffer[X].MtxView"), "camera_MtxView");
        assert_eq!(told(Which::Anno117, "((float)KERNEL + 1.0)"), "(float(KERNEL) + 1.0)");
        assert_eq!(told(Which::Anno117, "(uint3 id : SV_DispatchThreadID)"), "(uint3 id )");
    }

    #[test]
    fn lists_and_yes_or_no() {
        let own =
            "CONST_ARRAY_BEGIN(kernel, int2, 2)\n uint2(0, 0),\n uint2(1, 0),\n CONST_ARRAY_END;";
        let as_glsl = "int2 kernel[2] = int2[2](int2(uint2(0, 0)), int2(uint2(1, 0)));";
        assert_eq!(told(Which::Anno117, own), as_glsl);
        let own = "const bool isLow = ((uint(c) ^ p.x) & 1);";
        assert_eq!(told(Which::Anno117, own), "bool isLow = bool(((uint(c) ^ p.x) & 1u));");
    }

    #[test]
    fn the_right_one_of_functions_with_one_name() {
        let text = "float F(float n, float2 many) { return 1; }\nfloat F(float n, float one) { return {2}; }";
        let own = function(&words(text), "F", &["n", "one"]).unwrap();
        assert_eq!(own.concat(), "float F(float n, float one) { return {2}; }");
    }

    #[test]
    fn helpers_are_what_is_left() {
        let text =
            "#include \"a\"\n[numthreads(A, 1)]\nvoid cs() { x[1]; }\nint f() { }\ntechnique T { }";
        assert_eq!(helpers(&words(text)).unwrap().concat().trim(), "int f() { }");
    }
}
