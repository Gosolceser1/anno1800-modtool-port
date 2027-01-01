//! Works through functions of the shipped source on values that nobody knows yet, and writes down what they calculate:
//! `Shader` of app/hlsl_nodes.py.
use std::collections::HashMap;
use std::rc::Rc;

use super::read::{Expression, Function, Reader, Statement};
use super::{Input, NotFound, Program, size};

/// 1 to 4 numbers: *own* is a number or a triple, *last* the fourth.
#[derive(Debug)]
pub struct Value {
    size: usize,
    own: Input,
    last: Option<Input>,
}

#[derive(Clone, Debug)]
pub enum Thing {
    Value(Rc<Value>),
    /// A matrix.
    Rows(Rc<Vec<Rc<Value>>>),
    Struct(Rc<Vec<(String, Thing)>>),
    /// A picture or a way to read one goes by its name.
    Named(String),
}

type Known = Result<Rc<Value>, NotFound>;
/// In the order in which they were made.
type Scope = Vec<(String, Thing)>;

pub struct Shader {
    pub program: Program,
    structs: Vec<(String, Vec<(String, String)>)>,
    /// What the shader reads from outside.
    names: HashMap<String, Thing>,
    functions: Rc<Vec<Function>>,
}

fn value(size: usize, own: Input, last: Option<Input>) -> Rc<Value> {
    Rc::new(Value { size, own, last })
}

fn number(own: f64) -> Rc<Value> {
    value(1, Input::Number(own), None)
}

fn missing<T>(what: impl Into<String>) -> Result<T, NotFound> {
    Err(NotFound(what.into()))
}

fn named<'a>(scope: &'a [(String, Thing)], name: &str) -> Option<&'a Thing> {
    scope.iter().find(|own| own.0 == name).map(|own| &own.1)
}

fn put(scope: &mut Scope, name: &str, own: Thing) {
    match scope.iter_mut().find(|one| one.0 == name) {
        Some(one) => one.1 = own,
        None => scope.push((name.into(), own)),
    }
}

fn is_same(a: &Thing, b: &Thing) -> bool {
    match (a, b) {
        (Thing::Value(a), Thing::Value(b)) => Rc::ptr_eq(a, b),
        (Thing::Rows(a), Thing::Rows(b)) => Rc::ptr_eq(a, b),
        (Thing::Struct(a), Thing::Struct(b)) => Rc::ptr_eq(a, b),
        (Thing::Named(a), Thing::Named(b)) => a == b,
        _ => false,
    }
}

fn place(letter: char) -> Result<usize, NotFound> {
    let own = "xyzw".find(letter).or_else(|| "rgba".find(letter));
    own.ok_or_else(|| NotFound(format!("the part {letter}")))
}

/// The operation for all three numbers at once.
fn of_triples(operation: &str) -> Option<&'static str> {
    const ALL: [&str; 12] = [
        "vadd", "vsub", "vmul", "vdiv", "vmin", "vmax", "vabs", "vsign", "vmix", "vpow", "vsin",
        "vfrac",
    ];
    ALL.into_iter().find(|own| &own[1..] == operation)
}

impl Thing {
    pub fn number(own: f64) -> Self {
        Self::Value(number(own))
    }

    pub fn unknown(size: usize, own: Input) -> Self {
        Self::Value(value(size, own, None))
    }

    /// A matrix of these.
    pub fn rows(own: &[Self]) -> Result<Self, NotFound> {
        let own: Result<_, _> = own.iter().cloned().map(Self::value).collect();
        own.map(|own| Self::Rows(Rc::new(own)))
    }

    pub fn fields(own: Vec<(String, Self)>) -> Self {
        Self::Struct(Rc::new(own))
    }

    /// The number or the triple of a value.
    pub fn input(&self) -> Option<Input> {
        if let Self::Value(own) = self { Some(own.own.clone()) } else { None }
    }

    fn value(self) -> Known {
        if let Self::Value(own) = self {
            Ok(own)
        } else {
            missing("a number where something else is")
        }
    }
}

impl Shader {
    /// *functions*: their text.
    pub fn new(
        functions: &str,
        structs: Vec<(String, Vec<(String, String)>)>,
    ) -> Result<Self, NotFound> {
        let known: Vec<String> = structs.iter().map(|own| own.0.clone()).collect();
        let functions = Rc::new(Reader::new(functions, &known).functions()?);
        Ok(Self { program: Program::default(), structs, names: HashMap::new(), functions })
    }

    pub fn knows(&mut self, name: &str, own: Thing) {
        self.names.insert(name.into(), own);
    }

    /// Works through *body*, statements in braces. Its variables afterwards, with those of *scope*.
    pub fn run(&mut self, body: &str, mut scope: Scope) -> Result<Scope, NotFound> {
        let known: Vec<String> = self.structs.iter().map(|own| own.0.clone()).collect();
        self.block(&Reader::new(body, &known).block()?, &mut scope)?;
        Ok(scope)
    }

    fn block(&mut self, all: &[Statement], scope: &mut Scope) -> Result<Option<Thing>, NotFound> {
        for own in all {
            let found = self.statement(own, scope)?;
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// Something: the function ends with it.
    fn statement(&mut self, own: &Statement, scope: &mut Scope) -> Result<Option<Thing>, NotFound> {
        match own {
            Statement::Block(all) => return self.block(all, scope),
            Statement::Return(own) => return self.thing(own, scope).map(Some),
            Statement::If(question, yes, no) => {
                return self.branch(question, yes, no.as_deref(), scope);
            }
            Statement::New(kind, names) => {
                for (name, first) in names {
                    let own = match first {
                        None => self.empty(kind)?,
                        Some(first) => {
                            let own = self.thing(first, scope)?;
                            self.fitted(own, size(kind))?
                        }
                    };
                    put(scope, name, own);
                }
            }
            Statement::Set(target, own) => {
                let own = self.thing(own, scope)?;
                self.assign(target, own, scope)?;
            }
            Statement::Do(own) => drop(self.thing(own, scope)?),
        }
        Ok(None)
    }

    /// A known question picks its side. Else both are worked out and mixed.
    fn branch(
        &mut self,
        question: &Expression,
        yes: &Statement,
        no: Option<&Statement>,
        scope: &mut Scope,
    ) -> Result<Option<Thing>, NotFound> {
        let answer = self.value(question, scope)?.own.clone();
        if let Input::Number(answer) = answer {
            let side = if answer == 0.0 { no } else { Some(yes) };
            return side.map_or(Ok(None), |own| self.statement(own, scope));
        }
        let mut ends = [scope.clone(), scope.clone()];
        for (side, end) in [Some(yes), no].into_iter().zip(&mut ends) {
            if let Some(side) = side
                && self.statement(side, end)?.is_some()
            {
                return missing("a branch without a return in it");
            }
        }
        // What a side made itself ends with it.
        for (at, (name, own)) in scope.iter_mut().enumerate() {
            let (left, right) = (&ends[0][at].1, &ends[1][at].1);
            if is_same(left, right) {
                continue;
            }
            *own = self
                .either(left, right, &answer)?
                .ok_or_else(|| NotFound(format!("a branch that leaves {name} alone")))?;
        }
        Ok(None)
    }

    /// *left* where the *answer* is 1, *right* where it is 0. None: that cannot be calculated.
    fn either(
        &mut self,
        left: &Thing,
        right: &Thing,
        answer: &Input,
    ) -> Result<Option<Thing>, NotFound> {
        Ok(match (left, right) {
            _ if is_same(left, right) => Some(left.clone()),
            (Thing::Value(left), Thing::Value(right)) => {
                Some(Thing::Value(self.mix(right.clone(), left.clone(), answer)?))
            }
            (Thing::Struct(left), Thing::Struct(right)) => {
                let mut all = Vec::new();
                for ((name, left), (_, right)) in left.iter().zip(right.iter()) {
                    let Some(own) = self.either(left, right, answer)? else { return Ok(None) };
                    all.push((name.clone(), own));
                }
                Some(Thing::fields(all))
            }
            _ => None,
        })
    }

    fn empty(&self, kind: &str) -> Result<Thing, NotFound> {
        if let Some((_, fields)) = self.structs.iter().find(|own| own.0 == kind) {
            let fields = fields.iter().map(|(name, kind)| Ok((name.clone(), self.empty(kind)?)));
            return Ok(Thing::fields(fields.collect::<Result<_, NotFound>>()?));
        }
        let zeros = || Input::Triple([0.0; 3]);
        if kind == "float3x3" {
            return Ok(Thing::Rows(Rc::new((0..3).map(|_| value(3, zeros(), None)).collect())));
        }
        let size = size(kind).ok_or_else(|| NotFound(format!("the type {kind}")))?;
        let own = if size == 1 { Input::Number(0.0) } else { zeros() };
        Ok(Thing::Value(value(size, own, (size == 4).then_some(Input::Number(0.0)))))
    }

    fn known(&self, name: &str, scope: &Scope) -> Option<Thing> {
        let own = named(scope, name).or_else(|| self.names.get(name)).cloned();
        own.or_else(|| match name {
            "true" => Some(Thing::number(1.0)),
            "false" => Some(Thing::number(0.0)),
            _ => None,
        })
    }

    fn value(&mut self, own: &Expression, scope: &mut Scope) -> Known {
        self.thing(own, scope)?.value()
    }

    fn thing(&mut self, own: &Expression, scope: &mut Scope) -> Result<Thing, NotFound> {
        let own = match own {
            Expression::Number(own) => number(*own),
            Expression::Name(name) => {
                return self.known(name, scope).ok_or_else(|| NotFound(name.clone()));
            }
            Expression::Part(base, part) => match self.thing(base, scope)? {
                Thing::Struct(own) => {
                    return named(&own, part).cloned().ok_or_else(|| NotFound(part.clone()));
                }
                own => {
                    let own = own.value()?;
                    self.parts(own, part)?
                }
            },
            Expression::Row(base, row) => {
                let row = self.row(row, scope)?;
                let Thing::Rows(own) = self.thing(base, scope)? else {
                    return missing("a row of a matrix");
                };
                own.get(row).cloned().ok_or_else(|| NotFound(format!("row {row} of a matrix")))?
            }
            Expression::One(sign, own) => {
                let own = self.value(own, scope)?;
                match (sign.as_str(), &own.own) {
                    ("!", Input::Number(own)) => number(f64::from(*own == 0.0)),
                    ("!", _) => return missing("a calculation without !"),
                    ("+", _) => own,
                    _ => self.two("*", own, number(-1.0))?,
                }
            }
            Expression::Two(sign, left, right) => {
                let (left, right) = (self.value(left, scope)?, self.value(right, scope)?);
                self.two(sign, left, right)?
            }
            Expression::Call(name, inputs) => return self.call(name, inputs, scope),
            Expression::Either(question, yes, no) => {
                let Input::Number(answer) = self.value(question, scope)?.own else {
                    return missing("a ? that is known");
                };
                return self.thing(if answer == 0.0 { no } else { yes }, scope);
            }
        };
        Ok(Thing::Value(own))
    }

    fn row(&mut self, own: &Expression, scope: &mut Scope) -> Result<usize, NotFound> {
        match self.value(own, scope)?.own {
            Input::Number(own) if own >= 0.0 => Ok(own as usize),
            _ => missing("the number of a row"),
        }
    }

    fn assign(
        &mut self,
        target: &Expression,
        own: Thing,
        scope: &mut Scope,
    ) -> Result<(), NotFound> {
        let (base, made) = match target {
            Expression::Name(name) => {
                let before = named(scope, name).ok_or_else(|| NotFound(name.clone()))?;
                let size = if let Thing::Value(own) = before { Some(own.size) } else { None };
                let own = self.fitted(own, size)?;
                put(scope, name, own);
                return Ok(());
            }
            Expression::Row(base, row) => {
                let row = self.row(row, scope)?;
                let Thing::Rows(rows) = self.thing(base, scope)? else {
                    return missing("a row of a matrix");
                };
                let mut rows = rows.to_vec();
                let own = own.value()?;
                let place =
                    rows.get_mut(row).ok_or_else(|| NotFound(format!("row {row} of a matrix")))?;
                *place = self.sized(own, 3)?;
                (base, Thing::Rows(Rc::new(rows)))
            }
            Expression::Part(base, part) => match self.thing(base, scope)? {
                Thing::Struct(fields) => {
                    let mut fields = fields.to_vec();
                    let size = match named(&fields, part) {
                        Some(Thing::Value(own)) => Some(own.size),
                        Some(_) => None,
                        None => return missing(part.clone()),
                    };
                    let own = self.fitted(own, size)?;
                    put(&mut fields, part, own);
                    (base, Thing::fields(fields))
                }
                before => {
                    let (before, own) = (before.value()?, own.value()?);
                    let mut all: Vec<Input> = (0..before.size)
                        .map(|at| self.part(&before, at))
                        .collect::<Result<_, _>>()?;
                    for (at, letter) in part.chars().enumerate() {
                        let made = self.part(&own, at)?;
                        *all.get_mut(place(letter)?).ok_or_else(|| NotFound(part.clone()))? = made;
                    }
                    (base, Thing::Value(self.joined(all)))
                }
            },
            _ => return missing("something to write to"),
        };
        self.assign(base, made, scope)
    }

    // sizes

    fn part(&mut self, own: &Value, at: usize) -> Result<Input, NotFound> {
        if own.size == 1 {
            return Ok(own.own.clone());
        }
        if at >= own.size {
            return missing(format!("number {at} of {}", own.size));
        }
        Ok(match (&own.own, at) {
            (_, 3) => own.last.clone().ok_or_else(|| NotFound("a fourth number".into()))?,
            (Input::Triple(own), at) => Input::Number(own[at]),
            (Input::Step(step, _), at) if self.program.steps[*step].0 == "combine" => {
                self.program.steps[*step].1[at].clone()
            }
            (own, at) => self.program.output("separate", vec![own.clone()], at),
        })
    }

    fn joined(&mut self, mut all: Vec<Input>) -> Rc<Value> {
        let size = all.len();
        if size == 1 {
            return value(1, all.remove(0), None);
        }
        let last = if size == 4 { all.pop() } else { None };
        // Taken apart and put together again: unchanged.
        let whole = match all[..] {
            [Input::Step(a, 0), Input::Step(b, 1), Input::Step(c, 2)] if a == b && b == c => {
                let (operation, inputs) = &self.program.steps[a];
                (*operation == "separate").then(|| inputs[0].clone())
            }
            _ => None,
        };
        let own = whole.unwrap_or_else(|| {
            all.resize(3, Input::Number(0.0));
            self.program.step("combine", all)
        });
        value(size, own, last)
    }

    fn parts(&mut self, own: Rc<Value>, letters: &str) -> Known {
        let places: Vec<usize> = letters.chars().map(place).collect::<Result<_, _>>()?;
        if places == [0, 1, 2] && own.size > 2 {
            return Ok(value(3, own.own.clone(), None));
        }
        if places.iter().copied().eq(0..own.size) {
            return Ok(own);
        }
        let all = places.into_iter().map(|at| self.part(&own, at)).collect::<Result<_, _>>()?;
        Ok(self.joined(all))
    }

    fn fitted(&mut self, own: Thing, size: Option<usize>) -> Result<Thing, NotFound> {
        match (own, size) {
            (Thing::Value(own), Some(size)) => self.sized(own, size).map(Thing::Value),
            (own, _) => Ok(own),
        }
    }

    fn sized(&mut self, own: Rc<Value>, size: usize) -> Known {
        if own.size == size {
            return Ok(own);
        }
        if own.size == 1 {
            let one = || own.own.clone();
            let third = if size > 2 { one() } else { Input::Number(0.0) };
            let triple = self.program.step("combine", vec![one(), one(), third]);
            return Ok(value(size, triple, (size == 4).then(one)));
        }
        let all = (0..size).map(|at| self.part(&own, at)).collect::<Result<_, _>>()?;
        Ok(self.joined(all))
    }

    // calculations

    /// *operation* on single numbers, or its form for all parts at once. *share*: a single number that goes with either.
    fn both(
        &mut self,
        operation: &'static str,
        all: Vec<Rc<Value>>,
        share: Option<&Input>,
    ) -> Known {
        let size = all.iter().map(|own| own.size).max().unwrap_or(1);
        if size == 1 {
            let inputs = all.iter().map(|own| &own.own).chain(share).cloned().collect();
            return Ok(value(1, self.program.step(operation, inputs), None));
        }
        let Some(triple) = of_triples(operation) else {
            return missing(format!("{operation} of {size} numbers"));
        };
        let all: Vec<Rc<Value>> =
            all.into_iter().map(|own| self.sized(own, size)).collect::<Result<_, _>>()?;
        let own = self
            .program
            .step(triple, all.iter().map(|own| &own.own).chain(share).cloned().collect());
        let last = if size == 4 {
            let inputs =
                all.iter().filter_map(|own| own.last.as_ref()).chain(share).cloned().collect();
            Some(self.program.step(operation, inputs))
        } else {
            None
        };
        Ok(value(size, own, last))
    }

    fn two(&mut self, sign: &str, mut left: Rc<Value>, mut right: Rc<Value>) -> Known {
        let operation = match sign {
            "*" => {
                if right.size == 1 && left.size > 1 {
                    std::mem::swap(&mut left, &mut right);
                }
                if left.size == 1 && right.size > 1 {
                    let own = self.program.step("scale", vec![right.own.clone(), left.own.clone()]);
                    let last = right.last.clone();
                    let last =
                        last.map(|own| self.program.step("mul", vec![own, left.own.clone()]));
                    return Ok(value(right.size, own, last));
                }
                "mul"
            }
            "+" => "add",
            "-" => "sub",
            "/" => "div",
            ">" => "greater",
            "<" => {
                std::mem::swap(&mut left, &mut right);
                "greater"
            }
            _ => return missing(format!("a calculation without {sign}")),
        };
        self.both(operation, vec![left, right], None)
    }

    fn mix(&mut self, a: Rc<Value>, b: Rc<Value>, share: &Input) -> Known {
        self.both("mix", vec![a, b], Some(share))
    }

    fn power(&mut self, base: Rc<Value>, by: Rc<Value>) -> Known {
        if base.size == 1 {
            return self.both("pow", vec![base, by], None);
        }
        let by: Vec<Input> =
            (0..base.size).map(|at| self.part(&by, at)).collect::<Result<_, _>>()?;
        if base.size == 3 && by.iter().all(|own| *own == by[0]) {
            return Ok(value(
                3,
                self.program.step("vpow", vec![base.own.clone(), by[0].clone()]),
                None,
            ));
        }
        let mut all = Vec::new();
        for (at, by) in by.into_iter().enumerate() {
            let own = self.part(&base, at)?;
            all.push(self.program.step("pow", vec![own, by]));
        }
        Ok(self.joined(all))
    }

    fn call(
        &mut self,
        name: &str,
        inputs: &[Expression],
        scope: &mut Scope,
    ) -> Result<Thing, NotFound> {
        if ["ddx", "ddy"].contains(&name) {
            // The program that draws does it.
            return self.empty("float3");
        }
        if name.starts_with("SAMPLETEXTURE2D") || name.starts_with("SAMPLE_BINDLESS_TEXTURE2D") {
            return self.sampled(name, inputs, scope).map(Thing::Value);
        }
        match (name, inputs) {
            ("MATERIAL_CONSTANT", [_, own]) => return self.thing(own, scope),
            ("MATERIAL_TEX_INDEX", [_, Expression::Name(own)]) => {
                return Ok(Thing::Named(own.clone()));
            }
            _ => {}
        }
        if self.functions.iter().any(|own| own.name == name) {
            return self.function(name, inputs, scope);
        }
        let all: Vec<Thing> =
            inputs.iter().map(|own| self.thing(own, scope)).collect::<Result<_, _>>()?;
        if let ("MUL", [Thing::Rows(rows), Thing::Value(own)]) = (name, &all[..]) {
            let dots = rows
                .iter()
                .map(|row| self.program.step("dot", vec![row.own.clone(), own.own.clone()]));
            let dots = dots.collect();
            return Ok(Thing::Value(self.joined(dots)));
        }
        if let ("MUL", [Thing::Value(own), Thing::Rows(rows)]) = (name, &all[..]) {
            let mut scaled = Vec::new();
            for (at, row) in rows.iter().enumerate() {
                let part = value(1, self.part(own, at)?, None);
                scaled.push(self.two("*", part, row.clone())?);
            }
            let mut scaled = scaled.into_iter();
            let first = scaled.next().ok_or_else(|| NotFound("a matrix with rows".into()))?;
            return scaled.try_fold(first, |sum, row| self.two("+", sum, row)).map(Thing::Value);
        }
        let all: Vec<Rc<Value>> = all.into_iter().map(Thing::value).collect::<Result<_, _>>()?;
        if name == "MatrixFromRowVectors" {
            return Ok(Thing::Rows(Rc::new(all)));
        }
        self.built_in(name, &all).map(Thing::Value)
    }

    /// What the language itself has.
    fn built_in(&mut self, name: &str, all: &[Rc<Value>]) -> Known {
        if let ("int" | "uint", [own]) = (name, all)
            && own.size == 1
        {
            return Ok(value(1, self.program.step("trunc", vec![own.own.clone()]), None));
        }
        if let ("TeaRand", [a, b], Some(Thing::Struct(numbers))) =
            (name, all, self.names.get("TeaRand"))
        {
            let numbers = numbers.iter().filter_map(|own| own.1.input());
            let inputs = [a.own.clone(), b.own.clone()].into_iter().chain(numbers).collect();
            return Ok(value(1, self.program.step("tea", inputs), None));
        }
        if let Some(size) = size(name) {
            let mut parts = Vec::new();
            for own in all {
                for at in 0..own.size {
                    parts.push(self.part(own, at)?);
                }
            }
            if parts.is_empty() || parts.len() > 4 {
                return missing(format!("{name} of {} numbers", parts.len()));
            }
            let own = self.joined(parts);
            return self.sized(own, size);
        }
        match (name, all) {
            ("lerp", [a, b, share]) if share.size == 1 => {
                self.mix(a.clone(), b.clone(), &share.own)
            }
            ("pow", [base, by]) => self.power(base.clone(), by.clone()),
            ("saturate", [own]) if own.size > 1 => {
                let low = self.both("max", vec![own.clone(), number(0.0)], None)?;
                self.both("min", vec![low, number(1.0)], None)
            }
            ("dot", [a, b]) => {
                let size = a.size.min(3);
                let (a, b) = (self.sized(a.clone(), size)?, self.sized(b.clone(), size)?);
                Ok(value(1, self.program.step("dot", vec![a.own.clone(), b.own.clone()]), None))
            }
            ("cross" | "normalize", all) => {
                let operation = if name == "cross" { "cross" } else { "normalize" };
                let inputs = all.iter().map(|own| own.own.clone()).collect();
                let size = all.first().map_or(3, |own| own.size.min(3));
                Ok(value(size, self.program.step(operation, inputs), None))
            }
            // Two numbers have a nought as their third.
            ("length", [own]) if matches!(own.size, 2 | 3) => {
                Ok(value(1, self.program.step("length", vec![own.own.clone()]), None))
            }
            _ => {
                const PLAIN: [&str; 10] =
                    ["min", "max", "abs", "sign", "sqrt", "saturate", "sin", "cos", "frac", "fmod"];
                let own = PLAIN.into_iter().find(|own| *own == name);
                self.both(own.ok_or_else(|| NotFound(name.into()))?, all.to_vec(), None)
            }
        }
    }

    fn sampled(&mut self, name: &str, inputs: &[Expression], scope: &mut Scope) -> Known {
        let [picture, _, at, further @ ..] = inputs else { return missing(name) };
        let picture = match picture {
            Expression::Name(own) => own,
            Expression::Call(which, all) if which == "MATERIAL_TEX_INDEX" => match &all[..] {
                [_, Expression::Name(own)] => own,
                _ => return missing(name),
            },
            _ => return missing(name),
        };
        let at = self.value(at, scope)?.own.clone();
        let picture = match self.known(picture, scope) {
            Some(Thing::Named(own)) => own,
            _ => picture.clone(),
        };
        let mut all = vec![Input::Name(picture)];
        let operation = match further {
            [level, ..] if name.ends_with("_LOD") => {
                all.push(self.value(level, scope)?.own.clone());
                "texture_level"
            }
            _ => "texture",
        };
        all.push(at);
        let own = self.program.step(operation, all.clone());
        Ok(value(4, own, Some(self.program.output(operation, all, 1))))
    }

    fn function(
        &mut self,
        name: &str,
        inputs: &[Expression],
        scope: &mut Scope,
    ) -> Result<Thing, NotFound> {
        let mut all = Vec::new();
        for own in inputs {
            all.push(match own {
                Expression::Name(name) => {
                    self.known(name, scope).unwrap_or_else(|| Thing::Named(name.clone()))
                }
                own => self.thing(own, scope)?,
            });
        }
        let functions = self.functions.clone();
        // The version whose parameters have the sizes of what it gets.
        let wrong = |own: &&Function| {
            let is_wrong = |(input, wanted): &(&Thing, &super::read::Parameter)| matches!(input, Thing::Value(own) if size(&wanted.kind) != Some(own.size));
            all.iter().zip(&own.parameters).filter(is_wrong).count()
        };
        let versions =
            functions.iter().filter(|own| own.name == name && own.parameters.len() == all.len());
        let own = versions.min_by_key(wrong).ok_or_else(|| NotFound(name.into()))?;
        let mut inside = Scope::new();
        for (parameter, input) in own.parameters.iter().zip(all) {
            let kind = parameter.kind.as_str();
            let is_struct = self.structs.iter().any(|own| own.0 == kind);
            let is_number = size(kind).is_some() || kind == "float3x3" || is_struct;
            let input = match input {
                Thing::Named(_) => input,
                _ if is_number && parameter.is_new => self.empty(kind)?,
                input => self.fitted(input, size(kind))?,
            };
            put(&mut inside, &parameter.name, input);
        }
        let outer = self.names.clone();
        let pictures = inside.iter().filter(|own| matches!(own.1, Thing::Named(_))).cloned();
        self.names.extend(pictures);
        let found = self.block(&own.body, &mut inside);
        self.names = outer;
        let found = found?;
        for (parameter, input) in own.parameters.iter().zip(inputs).filter(|own| own.0.goes_out) {
            let made = named(&inside, &parameter.name).cloned();
            self.assign(input, made.ok_or_else(|| NotFound(parameter.name.clone()))?, scope)?;
        }
        // One that gives nothing back stands alone: nobody asks what it gave.
        Ok(found.unwrap_or_else(|| Thing::number(0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUNCTIONS: &str = "float Twice(float x) { return x * 2; }
        float3 Twice(float3 x) { return x * 3; }
        void Swap(inout float3 a, inout float3 b) { float3 c = a; a = b; b = c; }";

    /// What r is after *body* when a is (1, 2, 3), b (4, 5, 6) and t 0.25.
    fn run(body: &str) -> Input {
        let pair = vec![("one".into(), "float3".into()), ("two".into(), "float".into())];
        let mut own = Shader::new(FUNCTIONS, vec![("Pair".into(), pair)]).unwrap();
        let mut unknown = |size, name: &str| {
            let step = own.program.step("place", vec![Input::Name(name.into())]);
            (name.to_string(), Thing::unknown(size, step))
        };
        let scope = vec![unknown(3, "a"), unknown(3, "b"), unknown(1, "t")];
        let end = own.run(&format!("{{{body}}}"), scope).unwrap();
        let end = own.program.finished(vec![("r", named(&end, "r").unwrap().input().unwrap())]);
        let mut made: Vec<Input> = Vec::new();
        let found = |own: &Input, made: &[Input]| match own {
            Input::Step(step, output) => match &made[*step] {
                Input::Triple(own) if end.steps[*step].0 == "separate" => {
                    Input::Number(own[*output])
                }
                own => own.clone(),
            },
            own => own.clone(),
        };
        for (operation, inputs) in &end.steps {
            let inputs: Vec<Input> = inputs.iter().map(|own| found(own, &made)).collect();
            made.push(match (*operation, &inputs[0]) {
                ("place", Input::Name(name)) => match name.as_str() {
                    "a" => Input::Triple([1.0, 2.0, 3.0]),
                    "b" => Input::Triple([4.0, 5.0, 6.0]),
                    _ => Input::Number(0.25),
                },
                ("separate", own) => own.clone(),
                _ => super::super::worked(operation, &inputs).unwrap(),
            });
        }
        found(&end.outputs[0].1, &made)
    }

    #[test]
    fn what_a_body_calculates_is_written_down() {
        let triples = [
            ("float3 r = a * 2 + b.zyx;", [8.0, 9.0, 10.0]),
            ("float3 r = a; r.x = 9; r.yz = b.xy;", [9.0, 4.0, 5.0]),
            ("float3 r = 1 - a; r *= t;", [0.0, -0.25, -0.5]),
            ("float3 r = Twice(a);", [3.0, 6.0, 9.0]),
            ("Swap(a, b); float3 r = a;", [4.0, 5.0, 6.0]),
            ("Pair p; p.one = b; p.two = t; float3 r = p.one * p.two;", [1.0, 1.25, 1.5]),
            (
                "float3x3 m; m[0] = a; m[1] = b; m[2] = a; float3 r = MUL(float3(1, 2, 0), m);",
                [9.0, 12.0, 15.0],
            ),
            ("float3 r = a; if (t > 0) { r = b; } else r = 0;", [4.0, 5.0, 6.0]),
            (
                "Pair p; p.one = a; p.two = t; if (t > 1) { p.one = b; } float3 r = p.one * p.two;",
                [0.25, 0.5, 0.75],
            ),
        ];
        for (body, own) in triples {
            assert_eq!(run(body), Input::Triple(own), "{body}");
        }
        assert_eq!(run("float r = dot(a, b) - t;"), Input::Number(31.75));
        assert_eq!(run("float r = Twice(t);"), Input::Number(0.5));
    }
}
