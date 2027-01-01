//! Parts of the shipped shader source as plain text: what is left when some switches are set, a function, a struct.
//! The twin of `preprocessed` in app/material_params.py and of `Source` in app/hlsl_glsl.py.
use std::collections::HashMap;

use super::NotFound;

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn first_word(text: &str) -> &str {
    text.split(|letter| !is_word(letter)).next().unwrap_or("")
}

/// The question of an `#if`.
struct Question<'a> {
    left: &'a str,
    defined: &'a HashMap<String, String>,
}

impl Question<'_> {
    fn has(&mut self, sign: &str) -> bool {
        self.left = self.left.trim_start();
        let rest = self.left.strip_prefix(sign);
        self.left = rest.unwrap_or(self.left);
        rest.is_some()
    }

    fn word(&mut self) -> &str {
        self.left = self.left.trim_start();
        let (word, rest) = self.left.split_at(first_word(self.left).len());
        self.left = rest;
        word
    }

    fn any(&mut self) -> Option<i64> {
        let mut own = self.all()?;
        while self.has("||") {
            own = i64::from((self.all()? != 0) | (own != 0));
        }
        Some(own)
    }

    fn all(&mut self) -> Option<i64> {
        let mut own = self.compared()?;
        while self.has("&&") {
            own = i64::from((self.compared()? != 0) & (own != 0));
        }
        Some(own)
    }

    fn compared(&mut self) -> Option<i64> {
        type Compares = fn(&i64, &i64) -> bool;
        let signs: [(&str, Compares); 6] = [
            ("==", i64::eq),
            ("!=", i64::ne),
            (">=", i64::ge),
            ("<=", i64::le),
            (">", i64::gt),
            ("<", i64::lt),
        ];
        let mut own = self.one()?;
        while let Some((_, is_so)) = signs.iter().find(|(sign, _)| self.has(sign)) {
            own = i64::from(is_so(&own, &self.one()?));
        }
        Some(own)
    }

    fn one(&mut self) -> Option<i64> {
        if self.has("!") {
            return Some(i64::from(self.one()? == 0));
        }
        if self.has("(") {
            let own = self.any();
            self.has(")");
            return own;
        }
        let defined = self.defined;
        let word = self.word();
        if word == "defined" {
            let is_inside = self.has("(");
            let own = i64::from(defined.contains_key(self.word()));
            if is_inside {
                self.has(")");
            }
            return Some(own);
        }
        let known = || defined.get(word).and_then(|own| own.parse().ok()).unwrap_or(0);
        (!word.is_empty()).then(|| word.parse().unwrap_or_else(|_| known()))
    }
}

/// The lines of *code*, a source without its remarks, that are left when *switches* are set. What it includes is not
/// followed.
pub fn preprocessed(code: &str, switches: &[&str]) -> String {
    let mut defined: HashMap<String, String> =
        switches.iter().map(|&own| (own.into(), "1".into())).collect();
    let code = code.replace('\r', "").replace("\\\n", "");
    let (mut found, mut depth) = (String::new(), Vec::<(bool, bool)>::new());
    for line in code.lines() {
        let is_live = depth.iter().all(|own| own.0);
        let Some(rest) = line.trim_start().strip_prefix('#') else {
            if is_live {
                found += line;
                found.push('\n');
            }
            continue;
        };
        let rest = rest.trim_start();
        let word = first_word(rest);
        let rest = rest[word.len()..].trim();
        let is_so = |defined: &HashMap<_, _>| {
            Question { left: rest, defined }.any().is_some_and(|own| own != 0)
        };
        match word {
            "ifdef" | "ifndef" => {
                let is_so = defined.contains_key(first_word(rest)) == (word == "ifdef");
                depth.push((is_so, is_so));
            }
            "if" => {
                let is_so = is_so(&defined);
                depth.push((is_so, is_so));
            }
            "elif" | "else" => {
                if let Some(own) = depth.last_mut() {
                    let is_so = !own.1 && (word == "else" || is_so(&defined));
                    *own = (is_so, own.1 | is_so);
                }
            }
            "endif" => _ = depth.pop(),
            "define" if is_live => {
                let name = first_word(rest);
                defined.insert(name.into(), rest[name.len()..].trim().into());
            }
            "undef" if is_live => _ = defined.remove(first_word(rest)),
            _ => {}
        }
    }
    found
}

/// The text from *start* to the brace that closes the one before *inside*.
pub(crate) fn block(code: &str, start: usize, inside: usize) -> Option<&str> {
    let mut depth = 1;
    let (at, _) = code[inside..].char_indices().find(|(_, letter)| {
        depth += match letter {
            '{' => 1,
            '}' => -1,
            _ => 0,
        };
        depth == 0
    })?;
    Some(&code[start..=inside + at])
}

/// Every version of the function *name* that gives back nothing or numbers, in *code* without its remarks.
pub fn function(code: &str, name: &str) -> Result<String, NotFound> {
    const GIVES: [&str; 8] = ["void", "bool", "int", "uint", "float", "float2", "float3", "float4"];
    function_giving(code, name, &GIVES)
}

/// The same of one that gives back something of the types *gives*.
pub(crate) fn function_giving(code: &str, name: &str, gives: &[&str]) -> Result<String, NotFound> {
    let one = |(at, _): (usize, &str)| {
        let begins = code[..at].rfind('\n').map_or(0, |own| own + 1);
        let before = &code[begins..at];
        let rest = &code[at + name.len()..];
        let is_so = before.ends_with(char::is_whitespace) && gives.contains(&before.trim());
        let closes = rest.find(')').filter(|_| is_so && rest.trim_start().starts_with('('))?;
        let opens = closes
            + rest[closes..]
                .find(['{', ';'])
                .filter(|&own| rest[closes + own..].starts_with('{'))?;
        block(code, begins, at + name.len() + opens + 1)
    };
    let all: Vec<&str> = code.match_indices(name).filter_map(one).collect();
    if all.is_empty() { Err(NotFound(name.into())) } else { Ok(all.join("\n")) }
}

/// The fields of the struct *name*: what they are called, and of which type they are.
pub fn fields(code: &str, name: &str) -> Result<Vec<(String, String)>, NotFound> {
    let one = |own: &str| {
        let body = own.trim_start().strip_prefix(name)?.trim_start().strip_prefix('{')?;
        let field = |own: &str| {
            let mut words = own.split_whitespace();
            let (kind, name) = (words.next()?, words.next()?);
            Some((name.to_string(), kind.to_string()))
        };
        Some(body[..body.find('}')?].split(';').filter_map(field).collect())
    };
    code.split("struct ").skip(1).find_map(one).ok_or_else(|| NotFound(name.into()))
}

/// What a material has that leaves *name* out: `float name { ... default = 4.0 }`.
pub fn default(code: &str, name: &str) -> Option<String> {
    code.match_indices(name).find_map(|(at, _)| {
        let body = code[at + name.len()..].trim_start().strip_prefix('{')?;
        let mut is_text = false;
        let mut parts = body.split(|letter| {
            is_text ^= letter == '"';
            !is_text && matches!(letter, ',' | '}')
        });
        // The parts behind its brace belong to others.
        let ends = body.find('}')?;
        let own = parts.find_map(|own| {
            own.trim_start().strip_prefix("default")?.trim_start().strip_prefix('=')
        })?;
        let is_inside = (own.as_ptr() as usize - body.as_ptr() as usize) < ends;
        is_inside.then(|| own.trim().trim_matches('"').to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_choose_the_lines() {
        let code = "#ifdef A\na\n#elif defined(B) && C >= 2\nb\n#else\nc\n#endif\n#define D\n#if !defined D || 0\nd\n#endif\ne\n";
        assert_eq!(preprocessed(code, &["A", "B"]), "a\ne\n");
        assert_eq!(preprocessed(&format!("#define C 2\n{code}"), &["B"]), "b\ne\n");
        assert_eq!(preprocessed(code, &["B"]), "c\ne\n");
    }

    #[test]
    fn parts_are_cut_out() {
        let code = "float Two(float x) { if (x) { } return x; }\nfloat2 Two(float2 x);\nvoid B()\n{ Two(1); }\n\
                    struct Pair\n{\n float3 one;\n float two;\n};\nfloat size { desc = \"a, }\", default = 4.0 }\n";
        assert_eq!(function(code, "Two").unwrap(), "float Two(float x) { if (x) { } return x; }");
        assert!(function(code, "size").is_err());
        assert_eq!(fields(code, "Pair").unwrap()[1], ("two".to_string(), "float".to_string()));
        assert_eq!(
            default("X size { name = \"b, c\", default = 4.0 }", "size").as_deref(),
            Some("4.0")
        );
    }
}
