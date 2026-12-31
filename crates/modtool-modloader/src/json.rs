//! JSON, as the games write their settings in it, and as a GLB file has it.
use std::fmt;

/// Things in things: a file of settings has two or three levels.
const DEEPEST: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Nothing,
    Is(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    /// In the order of the file.
    Object(Vec<(String, Json)>),
}

impl From<f64> for Json {
    fn from(own: f64) -> Self {
        Self::Number(own)
    }
}

impl From<usize> for Json {
    fn from(own: usize) -> Self {
        Self::Number(own as f64)
    }
}

impl From<bool> for Json {
    fn from(own: bool) -> Self {
        Self::Is(own)
    }
}

impl From<&str> for Json {
    fn from(own: &str) -> Self {
        Self::Text(own.into())
    }
}

impl<T: Into<Json>> FromIterator<T> for Json {
    fn from_iter<I: IntoIterator<Item = T>>(own: I) -> Self {
        Self::List(own.into_iter().map(Into::into).collect())
    }
}

impl fmt::Display for Json {
    /// On one line. JSON has no word for what is no number: it is written as null.
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        let between =
            |to: &mut fmt::Formatter, at: usize| if at > 0 { to.write_str(",") } else { Ok(()) };
        match self {
            Self::Number(own) if own.is_finite() => write!(to, "{own}"),
            Self::Nothing | Self::Number(_) => to.write_str("null"),
            Self::Is(own) => write!(to, "{own}"),
            Self::Text(own) => quoted(own, to),
            Self::List(own) => {
                to.write_str("[")?;
                for (at, value) in own.iter().enumerate() {
                    between(to, at)?;
                    value.fmt(to)?;
                }
                to.write_str("]")
            }
            Self::Object(own) => {
                to.write_str("{")?;
                for (at, (name, value)) in own.iter().enumerate() {
                    between(to, at)?;
                    quoted(name, to)?;
                    to.write_str(":")?;
                    value.fmt(to)?;
                }
                to.write_str("}")
            }
        }
    }
}

fn quoted(text: &str, to: &mut fmt::Formatter) -> fmt::Result {
    to.write_str("\"")?;
    for letter in text.chars() {
        match letter {
            '"' | '\\' => write!(to, "\\{letter}")?,
            '\0'..' ' => write!(to, "\\u{:04x}", u32::from(letter))?,
            _ => write!(to, "{letter}")?,
        }
    }
    to.write_str("\"")
}

struct Reader<'a> {
    text: &'a str,
}

impl Json {
    /// None: it is damaged.
    pub fn read(text: &str) -> Option<Self> {
        let mut own = Reader {
            text: text.trim_start_matches('\u{feff}'),
        };
        let found = own.value(0)?;
        own.skip();
        own.text.is_empty().then_some(found)
    }

    pub fn get(&self, name: &str) -> Option<&Self> {
        let Self::Object(own) = self else { return None };
        own.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    /// Follow the names of *path* from object to object.
    pub fn at(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |own, name| own.get(name))
    }

    pub fn text(&self) -> Option<&str> {
        if let Self::Text(own) = self {
            Some(own)
        } else {
            None
        }
    }

    pub fn number(&self) -> Option<f64> {
        if let Self::Number(own) = self {
            Some(*own)
        } else {
            None
        }
    }

    pub fn is(&self) -> Option<bool> {
        if let Self::Is(own) = self {
            Some(*own)
        } else {
            None
        }
    }
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.text = self.text.trim_start();
    }

    fn takes(&mut self, wanted: &str) -> bool {
        self.skip();
        let rest = self.text.strip_prefix(wanted);
        self.text = rest.unwrap_or(self.text);
        rest.is_some()
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > DEEPEST {
            return None;
        }
        for (word, own) in [
            ("null", Json::Nothing),
            ("true", Json::Is(true)),
            ("false", Json::Is(false)),
        ] {
            if self.takes(word) {
                return Some(own);
            }
        }
        if self.takes("{") {
            let mut own = Vec::new();
            self.items("}", |reader| {
                let name = reader.string()?;
                let value = reader.takes(":").then(|| reader.value(depth + 1))??;
                own.push((name, value));
                Some(())
            })?;
            return Some(Json::Object(own));
        }
        if self.takes("[") {
            let mut own = Vec::new();
            self.items("]", |reader| {
                reader.value(depth + 1).map(|value| own.push(value))
            })?;
            return Some(Json::List(own));
        }
        if self.text.starts_with('"') {
            return self.string().map(Json::Text);
        }
        let is_part = |letter: char| letter.is_ascii_digit() || "+-.eE".contains(letter);
        let end = self
            .text
            .find(|letter| !is_part(letter))
            .unwrap_or(self.text.len());
        let (number, rest) = self.text.split_at(end);
        self.text = rest;
        number.parse().ok().map(Json::Number)
    }

    fn items(&mut self, end: &str, mut one: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        if self.takes(end) {
            return Some(());
        }
        loop {
            one(self)?;
            if !self.takes(",") {
                return self.takes(end).then_some(());
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.takes("\"").then_some(())?;
        let mut found = String::new();
        loop {
            let mut letters = self.text.chars();
            let letter = letters.next()?;
            self.text = letters.as_str();
            match letter {
                '"' => return Some(found),
                '\\' => {
                    let sign = letters.next()?;
                    self.text = letters.as_str();
                    found.push(match sign {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'u' => self.letter()?,
                        '"' | '\\' | '/' => sign,
                        _ => return None,
                    });
                }
                _ => found.push(letter),
            }
        }
    }

    /// `\u00e4`; one above 0xffff is written as two of them.
    fn letter(&mut self) -> Option<char> {
        let mut four = || {
            let (digits, rest) = self.text.split_at_checked(4)?;
            self.text = rest;
            u16::from_str_radix(digits, 16).ok()
        };
        let first = four()?;
        if !(0xd800..0xdc00).contains(&first) {
            return char::from_u32(first.into());
        }
        self.text = self.text.strip_prefix("\\u")?;
        let four = || {
            self.text
                .split_at_checked(4)
                .and_then(|(digits, _)| u16::from_str_radix(digits, 16).ok())
        };
        let both = [first, four()?];
        self.text = &self.text[4..];
        char::decode_utf16(both).next()?.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read() {
        let own = Json::read(
            "{\"A\": {\"B\": [1, -2.5e1, true], \"C\": \"x\\\"\\u00e4\\ud83d\\ude00\"}, \"D\": {}}",
        )
        .unwrap();
        assert_eq!(
            own.at(&["A", "B"]),
            Some(&Json::List(vec![
                Json::Number(1.0),
                Json::Number(-25.0),
                Json::Is(true)
            ]))
        );
        assert_eq!(own.at(&["A", "C"]).and_then(Json::text), Some("x\"ä😀"));
        assert_eq!(own.get("D"), Some(&Json::Object(Vec::new())));
        assert!(
            ["{", "{\"a\" 1}", "[1,]", "1 2", "\"\\ud800x\"", ""]
                .iter()
                .all(|text| Json::read(text).is_none())
        );
        assert_eq!(Json::read(&"[".repeat(5000)), None);
    }
}
