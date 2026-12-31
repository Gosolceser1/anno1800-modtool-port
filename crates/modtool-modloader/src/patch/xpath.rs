//! The paths in which a mod says what it means: XPath 1.0, as far as it is about elements and
//! texts. What is not in here is refused by name: attributes, namespaces, variables, and the axes
//! `following` and `preceding`.
use super::tree::{Kind, NONE, Place, TOP, Tree};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nodes(Vec<Place>),
    Text(Vec<u8>),
    Number(f64),
    Truth(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    Child,
    Descendant,
    DescendantOrSelf,
    Own,
    Parent,
    Ancestor,
    AncestorOrSelf,
    After,
    Before,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Name(Vec<u8>),
    AnyElement,
    Text,
    Node,
}

#[derive(Clone, Debug)]
pub struct Step {
    axis: Axis,
    test: Test,
    which: Vec<Expression>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Or,
    And,
    Equal,
    Unequal,
    Less,
    LessOrEqual,
    More,
    MoreOrEqual,
    Plus,
    Minus,
    Times,
    Divided,
    Rest,
    With,
}

#[derive(Clone, Debug)]
pub enum Expression {
    Two(Sign, Box<Expression>, Box<Expression>),
    Negative(Box<Expression>),
    Text(Vec<u8>),
    Number(f64),
    Call(String, Vec<Expression>),
    /// Of a set: those that also ...
    Which(Box<Expression>, Vec<Expression>),
    /// From another expression, the top or the node one stands at.
    Path(Start, Vec<Step>),
}

#[derive(Clone, Debug)]
pub enum Start {
    Here,
    Top,
    Of(Box<Expression>),
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Sign(&'static str),
    Name(String),
    Text(String),
    Number(f64),
}

/// The longer ones first.
const SIGNS: [&str; 21] = [
    "::", "//", "..", "!=", "<=", ">=", "/", ".", "[", "]", "(", ")", "@", ",", "|", "=", "<", ">",
    "+", "-", "*",
];

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut found: Vec<Token> = Vec::new();
    let mut rest = text.trim_start();
    let is_in_name = |own: char| own.is_alphanumeric() || matches!(own, '_' | '-' | '.');
    while let Some(first) = rest.chars().next() {
        let second = rest[first.len_utf8()..].chars().next();
        let is_number = first.is_ascii_digit()
            || first == '.' && second.is_some_and(|own| own.is_ascii_digit());
        let size = if matches!(first, '"' | '\'') {
            let end = rest[1..]
                .find(first)
                .ok_or_else(|| format!("no end of {rest}"))?;
            found.push(Token::Text(rest[1..=end].into()));
            end + 2
        } else if is_number {
            let is_in_it = |own: char| own.is_ascii_digit() || own == '.';
            let size = rest.find(|own| !is_in_it(own)).unwrap_or(rest.len());
            let number = rest[..size]
                .parse()
                .map_err(|_| format!("no number: {rest}"))?;
            found.push(Token::Number(number));
            size
        } else if first.is_alphabetic() || first == '_' {
            let size = rest.find(|own| !is_in_name(own)).unwrap_or(rest.len());
            found.push(Token::Name(rest[..size].into()));
            size
        } else {
            let sign = SIGNS.iter().find(|own| rest.starts_with(**own));
            let sign = sign.ok_or_else(|| format!("what is \"{first}\" in it"))?;
            found.push(Token::Sign(sign));
            sign.len()
        };
        rest = rest[size..].trim_start();
    }
    Ok(found)
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
}

impl Reader {
    fn is(&self, sign: &str) -> bool {
        matches!(self.tokens.get(self.at), Some(Token::Sign(own)) if *own == sign)
    }

    fn takes(&mut self, sign: &str) -> bool {
        let is = self.is(sign);
        self.at += usize::from(is);
        is
    }

    fn needs(&mut self, sign: &str) -> Result<(), String> {
        if self.takes(sign) {
            Ok(())
        } else {
            Err(format!("\"{sign}\" is missing"))
        }
    }

    /// The sign between two values that comes now, and how strongly it binds.
    fn sign(&self) -> Option<(Sign, u8)> {
        Some(match self.tokens.get(self.at)? {
            Token::Name(own) => match own.as_str() {
                "or" => (Sign::Or, 1),
                "and" => (Sign::And, 2),
                "div" => (Sign::Divided, 6),
                "mod" => (Sign::Rest, 6),
                _ => return None,
            },
            Token::Sign(own) => match *own {
                "=" => (Sign::Equal, 3),
                "!=" => (Sign::Unequal, 3),
                "<" => (Sign::Less, 4),
                "<=" => (Sign::LessOrEqual, 4),
                ">" => (Sign::More, 4),
                ">=" => (Sign::MoreOrEqual, 4),
                "+" => (Sign::Plus, 5),
                "-" => (Sign::Minus, 5),
                "*" => (Sign::Times, 6),
                "|" => (Sign::With, 7),
                _ => return None,
            },
            _ => return None,
        })
    }

    fn whole(&mut self, least: u8) -> Result<Expression, String> {
        let mut own = if self.takes("-") {
            Expression::Negative(Box::new(self.whole(7)?))
        } else {
            self.path()?
        };
        while let Some((sign, strength)) = self.sign().filter(|own| own.1 >= least) {
            self.at += 1;
            let other = self.whole(strength + 1)?;
            own = Expression::Two(sign, Box::new(own), Box::new(other));
        }
        Ok(own)
    }

    fn follows(&self, by: usize, sign: &str) -> bool {
        matches!(self.tokens.get(self.at + by), Some(Token::Sign(own)) if *own == sign)
    }

    fn path(&mut self) -> Result<Expression, String> {
        let start = match self.tokens.get(self.at) {
            Some(Token::Text(own)) => {
                let own = Expression::Text(own.clone().into_bytes());
                self.at += 1;
                self.filtered(own)?
            }
            Some(Token::Number(own)) => {
                let own = Expression::Number(*own);
                self.at += 1;
                self.filtered(own)?
            }
            Some(Token::Sign("(")) => {
                self.at += 1;
                let own = self.whole(0)?;
                self.needs(")")?;
                self.filtered(own)?
            }
            Some(Token::Name(own)) if self.follows(1, "(") && own != "text" && own != "node" => {
                let name = own.clone();
                self.at += 2;
                let mut with = Vec::new();
                while !self.takes(")") {
                    if !with.is_empty() {
                        self.needs(",")?;
                    }
                    with.push(self.whole(0)?);
                }
                self.filtered(Expression::Call(name, with))?
            }
            _ => return self.steps(Start::Here),
        };
        if self.is("/") || self.is("//") {
            self.steps(Start::Of(Box::new(start)))
        } else {
            Ok(start)
        }
    }

    fn filtered(&mut self, own: Expression) -> Result<Expression, String> {
        let which = self.which()?;
        Ok(if which.is_empty() {
            own
        } else {
            Expression::Which(Box::new(own), which)
        })
    }

    fn which(&mut self) -> Result<Vec<Expression>, String> {
        let mut found = Vec::new();
        while self.takes("[") {
            found.push(self.whole(0)?);
            self.needs("]")?;
        }
        Ok(found)
    }

    fn steps(&mut self, mut start: Start) -> Result<Expression, String> {
        let is_first = matches!(start, Start::Here);
        let mut steps = Vec::new();
        let any = || Step {
            axis: Axis::DescendantOrSelf,
            test: Test::Node,
            which: Vec::new(),
        };
        if is_first && self.is("/") {
            self.at += 1;
            start = Start::Top;
            let is_end = match self.tokens.get(self.at) {
                Some(Token::Name(_)) => false,
                Some(Token::Sign(own)) => !matches!(*own, "." | ".." | "*" | "@"),
                _ => true,
            };
            if is_end {
                return Ok(Expression::Path(start, steps));
            }
            steps.push(self.step()?);
        } else if is_first && self.is("//") {
            self.at += 1;
            start = Start::Top;
            steps.push(any());
            steps.push(self.step()?);
        } else if is_first {
            steps.push(self.step()?);
        }
        loop {
            if self.takes("//") {
                steps.push(any());
            } else if !self.takes("/") {
                break;
            }
            steps.push(self.step()?);
        }
        Ok(Expression::Path(start, shorter(steps)))
    }

    fn step(&mut self) -> Result<Step, String> {
        let step = |axis, test| Step {
            axis,
            test,
            which: Vec::new(),
        };
        let mut own = if self.takes(".") {
            step(Axis::Own, Test::Node)
        } else if self.takes("..") {
            step(Axis::Parent, Test::Node)
        } else if self.is("@") {
            return Err("attributes are not done".into());
        } else {
            let mut axis = Axis::Child;
            if let (Some(Token::Name(own)), true) =
                (self.tokens.get(self.at), self.follows(1, "::"))
            {
                axis = match own.as_str() {
                    "child" => Axis::Child,
                    "descendant" => Axis::Descendant,
                    "descendant-or-self" => Axis::DescendantOrSelf,
                    "self" => Axis::Own,
                    "parent" => Axis::Parent,
                    "ancestor" => Axis::Ancestor,
                    "ancestor-or-self" => Axis::AncestorOrSelf,
                    "following-sibling" => Axis::After,
                    "preceding-sibling" => Axis::Before,
                    own => return Err(format!("the axis {own} is not done")),
                };
                self.at += 2;
            }
            let test = match self.tokens.get(self.at) {
                Some(Token::Sign("*")) => Test::AnyElement,
                Some(Token::Name(own)) if self.follows(1, "(") => {
                    let test = match own.as_str() {
                        "text" => Test::Text,
                        "node" => Test::Node,
                        own => return Err(format!("{own}() is no step")),
                    };
                    self.at += 2;
                    if !self.is(")") {
                        return Err("\")\" is missing".into());
                    }
                    test
                }
                Some(Token::Name(own)) => Test::Name(own.clone().into_bytes()),
                own => return Err(format!("a name is missing, there is {own:?}")),
            };
            self.at += 1;
            step(axis, test)
        };
        own.which = self.which()?;
        Ok(own)
    }
}

/// `//X` as one step, where that is the same: not with a number in its brackets, which counts
/// within each parent.
fn shorter(steps: Vec<Step>) -> Vec<Step> {
    let mut found: Vec<Step> = Vec::with_capacity(steps.len());
    for mut own in steps {
        let is_any = |own: &Step| {
            own.axis == Axis::DescendantOrSelf && own.test == Test::Node && own.which.is_empty()
        };
        let is_same = own.axis == Axis::Child && !own.which.iter().any(counts);
        if is_same && found.last().is_some_and(is_any) {
            found.pop();
            own.axis = Axis::Descendant;
        }
        found.push(own);
    }
    found
}

/// Whether what stands in brackets asks for the place in the set.
fn counts(own: &Expression) -> bool {
    fn asks(own: &Expression) -> bool {
        match own {
            Expression::Two(_, one, other) => asks(one) || asks(other),
            Expression::Negative(own) | Expression::Which(own, _) => asks(own),
            Expression::Call(name, with) => {
                matches!(name.as_str(), "last" | "position") || with.iter().any(asks)
            }
            _ => false,
        }
    }
    let is_number = match own {
        Expression::Number(_) | Expression::Negative(_) => true,
        Expression::Two(own, ..) => {
            matches!(
                own,
                Sign::Plus | Sign::Minus | Sign::Times | Sign::Divided | Sign::Rest
            )
        }
        Expression::Call(name, _) => {
            matches!(name.as_str(), "count" | "number" | "string-length" | "sum")
        }
        _ => false,
    };
    is_number || asks(own)
}

pub fn read(text: &str) -> Result<Expression, String> {
    let mut reader = Reader {
        tokens: tokens(text)?,
        at: 0,
    };
    let own = reader.whole(0)?;
    match reader.tokens.get(reader.at) {
        None => Ok(own),
        Some(own) => Err(format!("{own:?} is too much")),
    }
}

fn number(text: &[u8]) -> f64 {
    let text = std::str::from_utf8(text).unwrap_or_default().trim();
    let is_one = text
        .bytes()
        .all(|own| own.is_ascii_digit() || matches!(own, b'.' | b'-'));
    if is_one {
        text.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

impl Value {
    pub fn is_true(&self) -> bool {
        match self {
            Self::Nodes(own) => !own.is_empty(),
            Self::Text(own) => !own.is_empty(),
            Self::Number(own) => *own != 0.0 && !own.is_nan(),
            Self::Truth(own) => *own,
        }
    }

    pub fn text(&self, tree: &Tree) -> Vec<u8> {
        match self {
            Self::Nodes(own) => own.first().map_or_else(Vec::new, |own| tree.text(*own)),
            Self::Text(own) => own.clone(),
            Self::Number(own) => own.to_string().into_bytes(),
            Self::Truth(own) => own.to_string().into_bytes(),
        }
    }

    fn number(&self, tree: &Tree) -> f64 {
        match self {
            Self::Number(own) => *own,
            Self::Truth(own) => f64::from(u8::from(*own)),
            own => number(&own.text(tree)),
        }
    }
}

/// Where one stands: the node, its place in the set and how many there are.
#[derive(Clone, Copy)]
struct Here {
    node: Place,
    place: usize,
    all: usize,
}

/// What *own* gives when one stands at *node*.
pub fn finds(tree: &mut Tree, own: &Expression, node: Place) -> Result<Value, String> {
    value(
        tree,
        own,
        Here {
            node,
            place: 1,
            all: 1,
        },
    )
}

fn compares(sign: Sign, order: Option<Ordering>) -> bool {
    match sign {
        Sign::Equal => order == Some(Ordering::Equal),
        Sign::Unequal => order != Some(Ordering::Equal),
        Sign::Less => order == Some(Ordering::Less),
        Sign::LessOrEqual => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        Sign::More => order == Some(Ordering::Greater),
        _ => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
    }
}

/// Of a set it is enough that one of it is so.
fn is_so(tree: &Tree, sign: Sign, one: &Value, other: &Value) -> bool {
    let is_equal = matches!(sign, Sign::Equal | Sign::Unequal);
    let is_truth = |own: &Value| matches!(own, Value::Truth(_));
    if is_truth(one) || is_truth(other) {
        let [one, other] = [one, other].map(|own| u8::from(own.is_true()));
        return compares(sign, Some(one.cmp(&other)));
    }
    let all = |own: &Value| match own {
        Value::Nodes(own) => own.iter().map(|own| Value::Text(tree.text(*own))).collect(),
        own => vec![own.clone()],
    };
    let others = all(other);
    all(one).iter().any(|one| {
        others.iter().any(|other| match (one, other) {
            (Value::Text(one), Value::Text(other)) if is_equal => {
                compares(sign, Some(one.cmp(other)))
            }
            _ => compares(sign, one.number(tree).partial_cmp(&other.number(tree))),
        })
    })
}

fn value(tree: &mut Tree, own: &Expression, here: Here) -> Result<Value, String> {
    Ok(match own {
        Expression::Text(own) => Value::Text(own.clone()),
        Expression::Number(own) => Value::Number(*own),
        Expression::Negative(own) => {
            let own = value(tree, own, here)?;
            Value::Number(-own.number(tree))
        }
        Expression::Two(sign, one, other) => two(tree, *sign, [one, other], here)?,
        Expression::Call(name, with) => call(tree, name, with, here)?,
        Expression::Which(own, which) => {
            let Value::Nodes(own) = value(tree, own, here)? else {
                return Err("brackets behind something that is no set".into());
            };
            let own = in_order(tree, own);
            Value::Nodes(those(tree, own, which)?)
        }
        Expression::Path(start, steps) => {
            let from = match start {
                Start::Here => vec![here.node],
                Start::Top => vec![TOP],
                Start::Of(own) => match value(tree, own, here)? {
                    Value::Nodes(own) => own,
                    _ => return Err("a path from something that is no set".into()),
                },
            };
            Value::Nodes(
                steps
                    .iter()
                    .try_fold(from, |from, own| goes(tree, &from, own))?,
            )
        }
    })
}

fn is_plain(own: &Step) -> bool {
    own.axis == Axis::Child && own.which.is_empty() && matches!(own.test, Test::Name(_))
}

/// Whether one of the elements at the end of *steps* says *text*: what nearly all brackets ask, and
/// of each entry of a list with a hundred thousand of them.
fn says(tree: &Tree, from: Place, steps: &[Step], text: &[u8]) -> bool {
    let Some((step, rest)) = steps.split_first() else {
        return tree.is_text(from, text);
    };
    tree.below(from)
        .filter(|own| fits(tree, *own, &step.test))
        .any(|own| says(tree, own, rest, text))
}

fn two(
    tree: &mut Tree,
    sign: Sign,
    [one, other]: [&Expression; 2],
    here: Here,
) -> Result<Value, String> {
    if let (Sign::Equal, Expression::Path(Start::Here, steps), Expression::Text(text)) =
        (sign, one, other)
        && steps.iter().all(is_plain)
    {
        return Ok(Value::Truth(says(tree, here.node, steps, text)));
    }
    let one = value(tree, one, here)?;
    // The second is not looked at when the first decides.
    match sign {
        Sign::Or if one.is_true() => return Ok(Value::Truth(true)),
        Sign::And if !one.is_true() => return Ok(Value::Truth(false)),
        _ => {}
    }
    let other = value(tree, other, here)?;
    let numbers = |tree: &Tree| (one.number(tree), other.number(tree));
    Ok(match sign {
        Sign::Or | Sign::And => Value::Truth(other.is_true()),
        Sign::With => match (one, other) {
            (Value::Nodes(mut one), Value::Nodes(other)) => {
                let known: HashSet<Place> = one.iter().copied().collect();
                one.extend(other.into_iter().filter(|own| !known.contains(own)));
                Value::Nodes(in_order(tree, one))
            }
            _ => return Err("\"|\" between things that are no sets".into()),
        },
        Sign::Plus => Value::Number(numbers(tree).0 + numbers(tree).1),
        Sign::Minus => Value::Number(numbers(tree).0 - numbers(tree).1),
        Sign::Times => Value::Number(numbers(tree).0 * numbers(tree).1),
        Sign::Divided => Value::Number(numbers(tree).0 / numbers(tree).1),
        Sign::Rest => Value::Number(numbers(tree).0 % numbers(tree).1),
        _ => Value::Truth(is_so(tree, sign, &one, &other)),
    })
}

fn call(tree: &mut Tree, name: &str, with: &[Expression], here: Here) -> Result<Value, String> {
    match (name, with.len()) {
        ("last", 0) => return Ok(Value::Number(here.all as f64)),
        ("position", 0) => return Ok(Value::Number(here.place as f64)),
        ("true", 0) => return Ok(Value::Truth(true)),
        ("false", 0) => return Ok(Value::Truth(false)),
        _ => {}
    }
    let mut own = Vec::with_capacity(with.len());
    for with in with {
        own.push(value(tree, with, here)?);
    }
    if own.is_empty() {
        own.push(Value::Nodes(vec![here.node]));
    }
    let text = |at: usize| own[at].text(tree);
    let has =
        |all: &[u8], part: &[u8]| part.is_empty() || all.windows(part.len()).any(|own| own == part);
    Ok(match (name, with.len()) {
        ("not", 1) => Value::Truth(!own[0].is_true()),
        ("boolean", 1) => Value::Truth(own[0].is_true()),
        ("contains", 2) => Value::Truth(has(&text(0), &text(1))),
        ("starts-with", 2) => Value::Truth(text(0).starts_with(&text(1))),
        ("concat", 2..) => Value::Text((0..own.len()).flat_map(text).collect()),
        ("string", 0 | 1) => Value::Text(text(0)),
        ("number", 0 | 1) => Value::Number(own[0].number(tree)),
        ("string-length", 0 | 1) => {
            Value::Number(String::from_utf8_lossy(&text(0)).chars().count() as f64)
        }
        ("normalize-space", 0 | 1) => {
            let text = String::from_utf8_lossy(&text(0)).into_owned();
            let words: Vec<&str> = text.split_ascii_whitespace().collect();
            Value::Text(words.join(" ").into_bytes())
        }
        ("name" | "local-name", 0 | 1) => match &own[0] {
            Value::Nodes(own) => Value::Text(
                own.first()
                    .map_or_else(Vec::new, |own| tree.name(*own).to_vec()),
            ),
            _ => return Err(format!("{name}() of something that is no set")),
        },
        ("count", 1) => match &own[0] {
            Value::Nodes(own) => Value::Number(own.len() as f64),
            _ => return Err("count() of something that is no set".into()),
        },
        ("sum", 1) => match &own[0] {
            Value::Nodes(own) => {
                Value::Number(own.iter().map(|own| number(&tree.text(*own))).sum())
            }
            _ => return Err("sum() of something that is no set".into()),
        },
        _ => return Err(format!("{name}() with {} is not done", with.len())),
    })
}

/// Those of *own*, in their order, for which each of *which* is so.
fn those(tree: &mut Tree, mut own: Vec<Place>, which: &[Expression]) -> Result<Vec<Place>, String> {
    for which in which {
        let all = own.len();
        let mut kept = Vec::new();
        for (at, node) in own.into_iter().enumerate() {
            let is_it = match value(
                tree,
                which,
                Here {
                    node,
                    place: at + 1,
                    all,
                },
            )? {
                Value::Number(own) => own == (at + 1) as f64,
                own => own.is_true(),
            };
            if is_it {
                kept.push(node);
            }
        }
        own = kept;
    }
    Ok(own)
}

fn fits(tree: &Tree, own: Place, test: &Test) -> bool {
    match test {
        Test::Node => true,
        Test::Text => tree.kind(own) == Kind::Text,
        Test::AnyElement => tree.kind(own) == Kind::Element,
        Test::Name(name) => tree.kind(own) == Kind::Element && tree.name(own) == name,
    }
}

/// The number in `Asset[Values/Standard/GUID='...']`: such an asset is known by it.
fn numbered(own: &Step) -> Option<&[u8]> {
    let Expression::Two(Sign::Equal, path, number) = own.which.first()? else {
        return None;
    };
    let (Expression::Path(Start::Here, steps), Expression::Text(number)) = (&**path, &**number)
    else {
        return None;
    };
    let names: [&[u8]; 3] = [b"Values", b"Standard", b"GUID"];
    let is_it = |(own, name): (&Step, &[u8])| {
        own.axis == Axis::Child
            && own.which.is_empty()
            && matches!(&own.test, Test::Name(own) if own == name)
    };
    let is_so = steps.len() == names.len() && steps.iter().zip(names).all(is_it);
    let is_asset = matches!(&own.test, Test::Name(own) if own == b"Asset");
    (is_so && is_asset).then_some(number)
}

fn goes(tree: &mut Tree, from: &[Place], step: &Step) -> Result<Vec<Place>, String> {
    if let (Axis::Descendant, [TOP], Test::Name(name)) = (step.axis, from, &step.test) {
        let mut found = match numbered(step) {
            Some(number) => tree.with_number(number),
            None => tree.with_name(name),
        };
        let is_jumbled = tree.is_jumbled(name);
        // Putting all in order takes longer than looking which are meant.
        let is_placed = step.which.iter().any(counts);
        if is_jumbled && is_placed {
            found = in_order(tree, found);
        }
        let found = those(tree, found, &step.which)?;
        return Ok(if is_jumbled && !is_placed {
            in_order(tree, found)
        } else {
            found
        });
    }
    let mut known = HashSet::new();
    let mut found = Vec::new();
    for &own in from {
        let all: Vec<Place> = {
            let tree = &*tree;
            let up = |own| std::iter::successors(tree.above(own), |own| tree.above(*own));
            let all: Box<dyn Iterator<Item = Place>> = match step.axis {
                Axis::Child => Box::new(tree.below(own)),
                Axis::Descendant => Box::new(tree.all(own)),
                Axis::DescendantOrSelf => Box::new([own].into_iter().chain(tree.all(own))),
                Axis::Own => Box::new([own].into_iter()),
                Axis::Parent => Box::new(tree.above(own).into_iter()),
                Axis::Ancestor => Box::new(up(own)),
                Axis::AncestorOrSelf => Box::new([own].into_iter().chain(up(own))),
                Axis::After => {
                    Box::new(std::iter::successors(tree.next(own), |own| tree.next(*own)))
                }
                Axis::Before => Box::new(std::iter::successors(tree.before(own), |own| {
                    tree.before(*own)
                })),
            };
            all.filter(|own| fits(tree, *own, &step.test)).collect()
        };
        for own in those(tree, all, &step.which)? {
            if from.len() == 1 || known.insert(own) {
                found.push(own);
            }
        }
    }
    Ok(found)
}

/// So few are compared with each other; for more the whole tree is gone through once.
const FEW: usize = 16;

/// The same nodes as they follow each other in the text.
fn in_order(tree: &Tree, mut own: Vec<Place>) -> Vec<Place> {
    if own.len() < 2 {
        return own;
    }
    if own.len() > FEW {
        let mut known: HashSet<Place> = own.iter().copied().collect();
        let mut found: Vec<Place> = Vec::with_capacity(own.len());
        found.extend([TOP].into_iter().filter(|own| known.remove(own)));
        found.extend(tree.all(TOP).filter(|own| known.remove(own)));
        // What a mod holds in its own list stands nowhere in the tree.
        found.extend(own.into_iter().filter(|own| known.contains(own)));
        return found;
    }
    let up = |own: Place| {
        let mut all: Vec<Place> =
            std::iter::successors(Some(own), |own| tree.above(*own)).collect();
        all.reverse();
        all
    };
    own.sort_by(|one, other| {
        let (one, other) = (up(*one), up(*other));
        let same = one
            .iter()
            .zip(&other)
            .take_while(|(one, other)| one == other)
            .count();
        match (one.get(same), other.get(same)) {
            (None, None) => Ordering::Equal,
            (None, _) => Ordering::Less,
            (_, None) => Ordering::Greater,
            (Some(&one), Some(&other)) => {
                let mut at = tree.next(one).unwrap_or(NONE);
                while at != NONE && at != other {
                    at = tree.next(at).unwrap_or(NONE);
                }
                if at == other {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            }
        }
    });
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "<L><G><A><N>1</N><P>5</P></A><A><N>2</N><P>7</P><A><N>3</N></A></A></G>\
        <G><A><N>4</N><P>x y</P></A></G><E/>\
        <Asset><Values><Standard><GUID>9</GUID></Standard></Values></Asset></L>";

    /// The texts of what *path* finds, or the value.
    fn found(path: &str) -> Result<String, String> {
        let mut tree = Tree::read(TEXT.into())?;
        let own = finds(&mut tree, &read(path)?, TOP)?;
        let text = |own: Vec<u8>| String::from_utf8(own).unwrap();
        Ok(match &own {
            Value::Nodes(own) => own
                .iter()
                .map(|own| text(tree.text(*own)))
                .collect::<Vec<_>>()
                .join(","),
            own => text(own.text(&tree)),
        })
    }

    #[test]
    fn paths_find_what_they_say() {
        for (path, wanted) in [
            ("/L/G/A/N", "1,2,4"),
            ("//A/N", "1,2,3,4"),
            ("//A[1]/N", "1,3,4"),
            ("(//A)[1]/N", "1"),
            ("(//A)[last()]/N", "4"),
            ("/L/G[2]/A/N", "4"),
            ("//A[N='2']/P", "7"),
            ("//A[A/N='3']/P", "7"),
            ("//G[A/P='x y']/A/N", "4"),
            ("//A[P>5]/N", "2"),
            ("//A[P >= 5 and N != 2]/N", "1"),
            ("//A[N='1' or N='4']/P", "5,x y"),
            ("//A[not(P)]/N", "3"),
            ("//A[contains(P, ' ')]/N", "4"),
            ("//N[.='3']/../../N", "2"),
            ("//N[text()='3']", "3"),
            ("//N[self::node()='3']", "3"),
            ("//A[N='1']/following-sibling::A/N", "2"),
            ("//A[N='2']/preceding-sibling::A[1]/N", "1"),
            ("//P | //N", "1,5,2,7,3,4,x y"),
            ("//Asset[Values/Standard/GUID='9']/Values/Standard", "9"),
            ("//Asset[Values/Standard/GUID='8']", ""),
            ("/*/*[last()-1]", ""),
            ("//N[ancestor::A[N='2']]", "2,3"),
            ("count(//A)", "4"),
            ("2 + 3 * 2 - 6 div 2", "5"),
            ("7 mod 4 = 3", "true"),
            ("count(//A[position() < 2])", "3"),
            ("not(//Z) and true()", "true"),
            ("//Z = 'x'", "false"),
        ] {
            assert_eq!(found(path).as_deref(), Ok(wanted), "{path}");
        }
    }

    #[test]
    fn what_is_not_done_is_refused() {
        for path in [
            "//A[@x]",
            "/L/",
            "//A[",
            "following::A",
            "id('1')",
            "$x",
            "",
            "a b",
        ] {
            assert!(found(path).is_err(), "{path}");
        }
    }
}
