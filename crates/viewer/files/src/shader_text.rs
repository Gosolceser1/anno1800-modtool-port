//! Parts of a shipped effect as GLSL. The games ship their effects as HLSL text; a pass that needs a function takes that
//! function's own text, so every number and formula in it is the game's. Only the words that the two languages spell
//! differently are changed here. The twin of app/hlsl_glsl.py.
use crate::game::Game;
use crate::nodes::source::{block, function, function_giving};

const WORDS: [(&str, &str); 19] = [
    ("float2", "vec2"),
    ("float3", "vec3"),
    ("float4", "vec4"),
    ("float2x2", "mat2"),
    ("float3x3", "mat3"),
    ("float4x4", "mat4"),
    ("int2", "ivec2"),
    ("uint2", "ivec2"),
    ("uint3", "ivec3"),
    ("0u", "0"),
    ("Texture2D", "sampler2D"),
    ("lerp", "mix"),
    ("frac", "fract"),
    ("uint", "int"),
    ("INSTANCE_ID_TYPE", "int"),
    ("VERTEX_ID_TYPE", "int"),
    // these are taken in GLSL
    ("input", "in_"),
    ("output", "out_"),
    ("static", ""),
];

/// What HLSL has built in. MUL takes a row there and a column here, and a matrix that is built row by row there is built
/// column by column here.
pub const HEAD: &str = "#define MUL(v, m) ((m) * (v))
#define STATIC_LOOP_HINT
#define DYNAMIC_BRANCH_HINT
#define clip(x) if ((x) < 0.0) discard
vec4 AbsPow(vec4 f, float e) { return pow(abs(f), vec4(e)); }
float saturate(float x) { return clamp(x, 0.0, 1.0); }
vec2 saturate(vec2 x) { return clamp(x, 0.0, 1.0); }
vec3 saturate(vec3 x) { return clamp(x, 0.0, 1.0); }
vec4 saturate(vec4 x) { return clamp(x, 0.0, 1.0); }
";

/// The text of a shader file without its remarks.
pub struct ShaderText {
    file: String,
    code: String,
}

impl ShaderText {
    pub fn read(game: &Game, file: &str) -> Result<Self, String> {
        let text = String::from_utf8_lossy(&game.bytes(file)?).replace('\r', "");
        Ok(Self::of(file, &text))
    }

    /// Of a *text* that is not in the game, called *file*.
    pub fn of(file: &str, text: &str) -> Self {
        let lines = text.split("\\\n").collect::<Vec<_>>().join(" ");
        Self { file: file.into(), code: bare(&lines) }
    }

    fn missing(&self, name: &str) -> String {
        format!("{name} in {}", self.file)
    }

    /// All of it, as it was shipped.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Every version of the function *name*.
    pub fn function(&self, name: &str) -> Result<String, String> {
        function(&self.code, name).map(|own| respelled(&own)).map_err(|_| self.missing(name))
    }

    /// The same of one that gives back the struct *kind*.
    pub fn function_giving(&self, kind: &str, name: &str) -> Result<String, String> {
        let own = function_giving(&self.code, name, &[kind]);
        own.map(|own| respelled(&own)).map_err(|_| self.missing(name))
    }

    /// What stands between *before* and *after*, the first time.
    pub fn between(&self, before: &str, after: char) -> Result<&str, String> {
        let own = self.code.split_once(before).and_then(|own| own.1.split_once(after));
        own.map(|own| own.0.trim()).ok_or_else(|| self.missing(before))
    }

    /// All from the first *from* to the first *to* after it, with both.
    pub fn passage(&self, from: &str, to: &str) -> Result<String, String> {
        let own = self.code.find(from).and_then(|at| {
            let rest = &self.code[at..];
            Some(&rest[..rest.find(to)? + to.len()])
        });
        own.map(respelled).ok_or_else(|| self.missing(from))
    }

    /// The fields of the constant buffer *name*, as they stand there.
    pub fn buffer(&self, name: &str) -> Result<&str, String> {
        let own =
            self.code.split_once(&format!("cbuffer {name}")).and_then(|own| own.1.split_once('{'));
        own.and_then(|own| own.1.split_once('}')).map(|own| own.0).ok_or_else(|| self.missing(name))
    }

    /// The names of all enums with their numbers.
    pub fn members(&self) -> Vec<(&str, &str)> {
        let bodies = self
            .code
            .split("enum ")
            .skip(1)
            .filter_map(|own| own.split_once('{')?.1.split_once('}'));
        let pairs = bodies.flat_map(|own| own.0.split(',')).filter_map(|own| own.split_once('='));
        pairs.map(|(name, number)| (name.trim(), number.trim())).collect()
    }

    /// A `#define` with arguments.
    pub fn macro_of(&self, name: &str) -> Result<String, String> {
        let one = |line: &str| {
            let rest = line.trim().strip_prefix("#define")?.trim_start();
            rest.strip_prefix(name)?
                .starts_with('(')
                .then(|| format!("#define {}\n", respelled(rest)))
        };
        self.code.lines().find_map(one).ok_or_else(|| self.missing(name))
    }

    pub fn structure(&self, name: &str) -> Result<String, String> {
        let begins = self.code.match_indices("struct").find_map(|(at, word)| {
            let rest = self.code[at + word.len()..].trim_start().strip_prefix(name)?.trim_start();
            let inside = self.code.len() - rest.strip_prefix('{')?.len();
            block(&self.code, at, inside)
        });
        begins.map(|own| respelled(own) + ";\n").ok_or_else(|| self.missing(name))
    }

    pub fn define(&self, name: &str) -> Result<String, String> {
        let one = |line: &str| {
            let rest = line.trim().strip_prefix("#define")?.trim_start().strip_prefix(name)?;
            let is_it = rest.starts_with(char::is_whitespace) && !rest.trim().is_empty();
            is_it.then(|| format!("#define {name} {}\n", respelled(rest.trim())))
        };
        self.code.lines().find_map(one).ok_or_else(|| self.missing(name))
    }
}

/// *text* without its remarks.
fn bare(text: &str) -> String {
    let (mut found, mut left) = (String::with_capacity(text.len()), text);
    while let Some(at) = left.find('/') {
        found.push_str(&left[..at]);
        left = &left[at..];
        let ends = if left.starts_with("//") {
            left.find('\n').unwrap_or(left.len())
        } else if left.starts_with("/*") {
            left.find("*/").map_or(left.len(), |own| own + 2)
        } else {
            found.push('/');
            1
        };
        left = &left[ends..];
    }
    found + left
}

fn respelled(text: &str) -> String {
    let is_word = |own: char| own.is_ascii_alphanumeric() || own == '_';
    let (mut found, mut left) = (String::with_capacity(text.len()), text);
    while let Some(first) = left.chars().next() {
        if is_word(first) {
            let ends = left.find(|own| !is_word(own)).unwrap_or(left.len());
            let word = &left[..ends];
            found.push_str(WORDS.iter().find(|own| own.0 == word).map_or(word, |own| own.1));
            left = &left[ends..];
        } else if let Some(rest) = left.strip_prefix(':').and_then(meaning) {
            found.truncate(found.trim_end().len());
            left = rest;
        } else {
            found.push(first);
            left = &left[first.len_utf8()..];
        }
    }
    lists(found)
}

/// What follows on the meaning of a field, as `: TEXCOORD(0)`, when *text* begins with one.
fn meaning(text: &str) -> Option<&str> {
    let text = text.trim_start();
    if !["SV_", "TEXCOORD", "COLOR"].iter().any(|own| text.starts_with(own)) {
        return None;
    }
    let ends =
        text.find(|own: char| !own.is_ascii_alphanumeric() && own != '_').unwrap_or(text.len());
    let rest = &text[ends..];
    let number = rest.trim_start().strip_prefix('(').and_then(|own| own.split_once(')'));
    Some(number.filter(|own| own.0.trim().parse::<u32>().is_ok()).map_or(rest, |own| own.1))
}

/// `vec2 own[4] = { a, b }` as `vec2 own[4] = vec2[4](a, b)`.
fn lists(text: String) -> String {
    let (mut found, mut left) = (String::with_capacity(text.len()), &text[..]);
    while let Some(at) = left.find('{') {
        let (before, rest) = left.split_at(at);
        found.push_str(before);
        let kind = || {
            let own = before.trim_end().strip_suffix('=')?.trim_end().strip_suffix(']')?;
            let (own, many) = own.rsplit_once('[')?;
            let kind = own.trim_end().rsplit_once(char::is_whitespace)?.0.trim_end();
            let kind = kind.rsplit(char::is_whitespace).next()?;
            Some((format!("{kind}[{many}]"), rest[1..].split_once('}')?))
        };
        if let Some((kind, (inside, behind))) = kind() {
            let inside = inside.trim_end();
            found.push_str(&format!("{kind}({})", inside.strip_suffix(',').unwrap_or(inside)));
            left = behind;
        } else {
            found.push('{');
            left = &rest[1..];
        }
    }
    found + left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_is_spelled_as_glsl() {
        let text = "// no\nvoid vsOne(in float3 a : TEXCOORD(0), uint b : SV_InstanceID, out float4 output)\n{\n\
                    const float2 own[2] = { float2(1, 2), float2(3, 4) };\noutput = lerp(a, b); /* no */ }";
        let own = ShaderText::of("x", text);
        let wanted = "void vsOne(in vec3 a, int b, out vec4 out_)\n{\n\
                      const vec2 own[2] = vec2[2]( vec2(1, 2), vec2(3, 4));\nout_ = mix(a, b);  }";
        assert_eq!(own.function("vsOne").unwrap(), wanted);
        assert!(own.function("vsTwo").is_err() && own.structure("One").is_err());
    }

    #[test]
    fn a_struct_and_a_define_come_whole() {
        let own = ShaderText::of(
            "x",
            "struct One\n{ float2 a : COLOR0; };\n#define P 2.5\n#define M(a, b) (a + \\\n b)\n",
        );
        assert_eq!(own.structure("One").unwrap(), "struct One\n{ vec2 a; };\n");
        assert_eq!(own.define("P").unwrap(), "#define P 2.5\n");
        assert_eq!(own.macro_of("M").unwrap(), "#define M(a, b) (a +   b)\n");
    }
}
