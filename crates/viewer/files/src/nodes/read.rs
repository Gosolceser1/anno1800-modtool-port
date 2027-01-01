//! The words of a shader function put together to statements: `_Reader` of app/hlsl_nodes.py.
use super::{NotFound, size};

const IGNORED: [&str; 5] = ["const", "DYNAMIC_BRANCH_HINT", "STATIC_LOOP_HINT", "in", "uniform"];
const LEVELS: [&[&str]; 6] =
    [&["||"], &["&&"], &["==", "!="], &["<", ">", "<=", ">="], &["+", "-"], &["*", "/"]];

#[derive(Clone, Debug)]
pub enum Expression {
    Number(f64),
    Name(String),
    Part(Box<Self>, String),
    Row(Box<Self>, Box<Self>),
    One(String, Box<Self>),
    Two(String, Box<Self>, Box<Self>),
    Call(String, Vec<Self>),
    /// Question, yes, no: `a ? b : c`.
    Either(Box<Self>, Box<Self>, Box<Self>),
}

#[derive(Clone, Debug)]
pub enum Statement {
    Block(Vec<Self>),
    If(Expression, Box<Self>, Option<Box<Self>>),
    Return(Expression),
    /// Variables of that type, with their first values.
    New(String, Vec<(String, Option<Expression>)>),
    Set(Expression, Expression),
    Do(Expression),
}

pub struct Parameter {
    pub kind: String,
    pub name: String,
    pub goes_out: bool,
    /// Its value on the way in does not count.
    pub is_new: bool,
}

pub struct Function {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub body: Vec<Statement>,
}

pub struct Reader<'a> {
    words: Vec<&'a str>,
    at: usize,
    structs: &'a [String],
}

fn words(text: &str) -> Vec<&str> {
    let (mut found, mut rest) = (Vec::new(), text.trim_start());
    while let Some(first) = rest.chars().next() {
        let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        let is_number = first.is_ascii_digit()
            || first == '.' && rest[1..].starts_with(|own: char| own.is_ascii_digit());
        let end = if is_number {
            let ends = |(at, letter): (usize, char)| {
                let is_power = matches!(letter, '-' | '+') && rest[..at].ends_with(['e', 'E']);
                (!is_word(letter) && letter != '.' && !is_power).then_some(at)
            };
            rest.char_indices().find_map(ends).unwrap_or(rest.len())
        } else if is_word(first) {
            rest.find(|own| !is_word(own)).unwrap_or(rest.len())
        } else {
            let is_pair = rest.starts_with("&&")
                || rest.starts_with("||")
                || "-+*/=!<>".contains(first) && rest[1..].starts_with('=');
            if is_pair { 2 } else { first.len_utf8() }
        };
        found.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    found.retain(|own| !IGNORED.contains(own));
    found
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str, structs: &'a [String]) -> Self {
        Self { words: words(text), at: 0, structs }
    }

    fn peek(&self) -> &'a str {
        self.words.get(self.at).copied().unwrap_or("")
    }

    fn take(&mut self) -> Result<&'a str, NotFound> {
        let own =
            self.words.get(self.at).ok_or_else(|| NotFound("the end of a function".into()))?;
        self.at += 1;
        Ok(own)
    }

    fn has(&mut self, wanted: &str) -> bool {
        let is_so = self.peek() == wanted;
        self.at += usize::from(is_so);
        is_so
    }

    fn needs(&mut self, wanted: &str) -> Result<(), NotFound> {
        let left = &self.words[self.at.min(self.words.len())..];
        let left = left[..left.len().min(8)].join(" ");
        if self.has(wanted) { Ok(()) } else { Err(NotFound(format!("{wanted} before {left:?}"))) }
    }

    pub fn functions(&mut self) -> Result<Vec<Function>, NotFound> {
        let mut found = Vec::new();
        while !self.peek().is_empty() {
            self.take()?; // what it gives back
            let name = self.take()?.to_string();
            let mut parameters = Vec::new();
            self.needs("(")?;
            while !self.has(")") {
                let (is_new, goes_through) = (self.has("out"), self.has("inout"));
                let (kind, name) = (self.take()?.to_string(), self.take()?.to_string());
                parameters.push(Parameter { kind, name, goes_out: is_new || goes_through, is_new });
                self.has(",");
            }
            found.push(Function { name, parameters, body: self.block()? });
        }
        Ok(found)
    }

    pub fn block(&mut self) -> Result<Vec<Statement>, NotFound> {
        self.needs("{")?;
        let mut found = Vec::new();
        while !self.has("}") {
            found.push(self.statement()?);
        }
        Ok(found)
    }

    fn statement(&mut self) -> Result<Statement, NotFound> {
        if self.peek() == "{" {
            return Ok(Statement::Block(self.block()?));
        }
        if self.has("if") {
            self.needs("(")?;
            let question = self.expression(0)?;
            self.needs(")")?;
            let yes = Box::new(self.statement()?);
            let no = if self.has("else") { Some(Box::new(self.statement()?)) } else { None };
            return Ok(Statement::If(question, yes, no));
        }
        let kind = self.peek();
        let own = if self.has("return") {
            Statement::Return(self.expression(0)?)
        } else if size(kind).is_some()
            || kind == "float3x3"
            || self.structs.iter().any(|own| own == kind)
        {
            self.take()?;
            let mut names = Vec::new();
            loop {
                let name = self.take()?.to_string();
                names.push((name, if self.has("=") { Some(self.expression(0)?) } else { None }));
                if !self.has(",") {
                    break;
                }
            }
            Statement::New(kind.into(), names)
        } else {
            self.assignment()?
        };
        self.needs(";")?;
        Ok(own)
    }

    fn assignment(&mut self) -> Result<Statement, NotFound> {
        let target = self.expression(0)?;
        let sign = self.peek();
        if self.has("=") {
            return Ok(Statement::Set(target, self.expression(0)?));
        }
        if !["+=", "-=", "*=", "/="].contains(&sign) {
            return Ok(Statement::Do(target));
        }
        self.take()?;
        let value = Expression::Two(
            sign[..1].into(),
            Box::new(target.clone()),
            Box::new(self.expression(0)?),
        );
        Ok(Statement::Set(target, value))
    }

    fn expression(&mut self, level: usize) -> Result<Expression, NotFound> {
        let Some(signs) = LEVELS.get(level) else { return self.single() };
        let mut left = self.expression(level + 1)?;
        while signs.contains(&self.peek()) {
            let sign = self.take()?.into();
            left = Expression::Two(sign, Box::new(left), Box::new(self.expression(level + 1)?));
        }
        if level == 0 && self.has("?") {
            let yes = Box::new(self.expression(0)?);
            self.needs(":")?;
            return Ok(Expression::Either(Box::new(left), yes, Box::new(self.expression(0)?)));
        }
        Ok(left)
    }

    fn single(&mut self) -> Result<Expression, NotFound> {
        let word = self.take()?;
        if ["-", "+", "!"].contains(&word) {
            return Ok(Expression::One(word.into(), Box::new(self.single()?)));
        }
        let mut own = if word == "(" {
            let own = self.expression(0)?;
            self.needs(")")?;
            own
        } else if word.starts_with(|own: char| own.is_ascii_digit() || own == '.') {
            let number = word.trim_end_matches(['f', 'h']).parse();
            Expression::Number(number.map_err(|_| NotFound(format!("a number in {word}")))?)
        } else {
            Expression::Name(word.into())
        };
        loop {
            own = if self.has(".") {
                Expression::Part(Box::new(own), self.take()?.into())
            } else if self.has("[") {
                let row = self.expression(0)?;
                self.needs("]")?;
                Expression::Row(Box::new(own), Box::new(row))
            } else if self.has("(") {
                let Expression::Name(name) = own else {
                    return Err(NotFound("the name of a function".into()));
                };
                let mut all = Vec::new();
                while !self.has(")") {
                    all.push(self.expression(0)?);
                    self.has(",");
                }
                Expression::Call(name, all)
            } else {
                return Ok(own);
            };
        }
    }
}
