//! A function of the shipped shader source as a list of plain calculations, for a program that cannot run a shader:
//! Blender makes a node of each (app/node_program.py). All numbers and formulas in the list are those of the source.
//! The twin of app/hlsl_nodes.py; the rocks of Anno 1800: `rocks`.
pub mod changes;
pub mod night;
mod read;
pub mod relief;
pub mod rocks;
pub mod rooms;
pub mod second;
pub(crate) mod source;
pub mod waves;
pub mod wind;
mod work;

use std::collections::HashMap;
use std::fmt;

use crate::json::Json;

/// The shipped source has no such part, or one that is not known here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotFound(pub String);

impl fmt::Display for NotFound {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        write!(to, "NOT FOUND: {}", self.0)
    }
}

/// How many numbers a type has.
fn size(kind: &str) -> Option<usize> {
    Some(match kind {
        "float" | "int" | "uint" | "bool" => 1,
        "float2" => 2,
        "float3" => 3,
        "float4" => 4,
        _ => return None,
    })
}

/// What a calculation works with.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Number(f64),
    Triple([f64; 3]),
    Name(String),
    /// What the step of that number gave; its second output is the fourth number of a picture.
    Step(usize, usize),
}

impl Input {
    fn json(&self) -> Json {
        match self {
            Self::Number(own) => (*own).into(),
            Self::Triple(own) => Json::from_iter(*own),
            Self::Name(own) => own.as_str().into(),
            Self::Step(step, output) => Json::from_iter([*step, *output]),
        }
    }
}

type Step = (&'static str, Vec<Input>);

/// Collects the steps. What is known is worked out here.
#[derive(Default)]
struct Program {
    steps: Vec<Step>,
    known: HashMap<String, usize>,
}

/// Steps with only what the outputs need.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub steps: Vec<Step>,
    pub outputs: Vec<(&'static str, Input)>,
}

fn sign(own: f64) -> f64 {
    f64::from(i8::from(own > 0.0) - i8::from(own < 0.0))
}

fn divide(a: f64, b: f64) -> f64 {
    if b == 0.0 { 0.0 } else { a / b }
}

fn power(a: f64, b: f64) -> f64 {
    if a > 0.0 || b > 0.0 { a.powf(b) } else { 0.0 }
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// What an operation gives for numbers that are known; None: that has to be done in Blender.
fn worked(operation: &str, inputs: &[Input]) -> Option<Input> {
    use Input::{Number, Triple};
    let each = |one: fn(f64, f64) -> f64, a: &[f64; 3], b: &[f64; 3]| {
        Some(Triple(std::array::from_fn(|at| one(a[at], b[at]))))
    };
    let number = match (operation, inputs) {
        ("add", [Number(a), Number(b)]) => a + b,
        ("sub", [Number(a), Number(b)]) => a - b,
        ("mul", [Number(a), Number(b)]) => a * b,
        ("div", [Number(a), Number(b)]) => divide(*a, *b),
        ("pow", [Number(a), Number(b)]) => power(*a, *b),
        ("min", [Number(a), Number(b)]) => a.min(*b),
        ("max", [Number(a), Number(b)]) => a.max(*b),
        ("greater", [Number(a), Number(b)]) => f64::from(a > b),
        ("abs", [Number(a)]) => a.abs(),
        ("sign", [Number(a)]) => sign(*a),
        ("sqrt", [Number(a)]) => a.max(0.0).sqrt(),
        ("sin", [Number(a)]) => a.sin(),
        ("cos", [Number(a)]) => a.cos(),
        ("trunc", [Number(a)]) => a.trunc(),
        ("frac", [Number(a)]) => a - a.floor(),
        ("fmod", [Number(a), Number(b)]) if *b != 0.0 => a % b,
        ("length", [Triple(a)]) => dot(a, a).sqrt(),
        ("saturate", [Number(a)]) => a.clamp(0.0, 1.0),
        ("mix", [Number(a), Number(b), Number(share)]) => a + (b - a) * share,
        ("dot", [Triple(a), Triple(b)]) => dot(a, b),
        ("vadd", [Triple(a), Triple(b)]) => return each(|a, b| a + b, a, b),
        ("vsub", [Triple(a), Triple(b)]) => return each(|a, b| a - b, a, b),
        ("vmul", [Triple(a), Triple(b)]) => return each(|a, b| a * b, a, b),
        ("vdiv", [Triple(a), Triple(b)]) => return each(divide, a, b),
        ("vmin", [Triple(a), Triple(b)]) => return each(f64::min, a, b),
        ("vmax", [Triple(a), Triple(b)]) => return each(f64::max, a, b),
        ("vabs", [Triple(a)]) => return Some(Triple(a.map(f64::abs))),
        ("vsign", [Triple(a)]) => return Some(Triple(a.map(sign))),
        ("vsin", [Triple(a)]) => return Some(Triple(a.map(f64::sin))),
        ("vfrac", [Triple(a)]) => return Some(Triple(a.map(|own| own - own.floor()))),
        ("scale", [Triple(a), Number(by)]) => return Some(Triple(a.map(|own| own * by))),
        ("vpow", [Triple(a), Number(by)]) => return Some(Triple(a.map(|own| power(own, *by)))),
        ("vmix", [Triple(a), Triple(b), Number(share)]) => {
            return Some(Triple(std::array::from_fn(|at| a[at] + (b[at] - a[at]) * share)));
        }
        ("cross", [Triple(a), Triple(b)]) => {
            let part = |x: usize, y: usize| a[x] * b[y] - a[y] * b[x];
            return Some(Triple([part(1, 2), part(2, 0), part(0, 1)]));
        }
        ("normalize", [Triple(a)]) => {
            let length = dot(a, a).sqrt();
            return Some(Triple(a.map(|own| divide(own, length))));
        }
        ("combine", [Number(x), Number(y), Number(z)]) => return Some(Triple([*x, *y, *z])),
        _ => return None,
    };
    Some(Number(number))
}

/// The input that a step would only hand on.
fn handed_on(operation: &str, inputs: &[Input]) -> Option<Input> {
    let is = |at: usize, wanted: f64| matches!(inputs.get(at), Some(Input::Number(own)) if *own == wanted);
    let at = match operation {
        "mul" | "div" | "scale" | "pow" if is(1, 1.0) => 0,
        "mul" if is(0, 1.0) => 1,
        "add" | "sub" if is(1, 0.0) => 0,
        "add" if is(0, 0.0) => 1,
        "mix" | "vmix" if is(2, 1.0) => 1,
        "mix" | "vmix" if is(2, 0.0) => 0,
        _ => return None,
    };
    inputs.get(at).cloned()
}

impl Program {
    fn step(&mut self, operation: &'static str, inputs: Vec<Input>) -> Input {
        self.output(operation, inputs, 0)
    }

    fn output(&mut self, operation: &'static str, inputs: Vec<Input>, output: usize) -> Input {
        if let Some(own) = worked(operation, &inputs).or_else(|| handed_on(operation, &inputs)) {
            return own;
        }
        let next = self.steps.len();
        let step = *self.known.entry(format!("{operation} {inputs:?}")).or_insert(next);
        if step == next {
            self.steps.push((operation, inputs));
        }
        Input::Step(step, output)
    }

    fn finished(self, outputs: Vec<(&'static str, Input)>) -> Finished {
        let mut places = vec![None; self.steps.len()];
        let mut waiting: Vec<&Input> = outputs.iter().map(|own| &own.1).collect();
        while let Some(own) = waiting.pop() {
            if let Input::Step(step, _) = own
                && places[*step].replace(0).is_none()
            {
                waiting.extend(&self.steps[*step].1);
            }
        }
        places.iter_mut().flatten().enumerate().for_each(|(at, own)| *own = at);
        let moved = |own: Input| match own {
            Input::Step(step, output) => Input::Step(places[step].unwrap_or(step), output),
            own => own,
        };
        let needed = self.steps.into_iter().zip(&places).filter(|own| own.1.is_some());
        let steps =
            needed.map(|((name, inputs), _)| (name, inputs.into_iter().map(moved).collect()));
        Finished {
            steps: steps.collect(),
            outputs: outputs.into_iter().map(|(name, own)| (name, moved(own))).collect(),
        }
    }
}

impl Finished {
    /// `steps` and `outputs`, as app/node_program.py reads them.
    pub fn json(&self) -> [(String, Json); 2] {
        let step = |(operation, inputs): &Step| {
            Json::from_iter(
                std::iter::once((*operation).into()).chain(inputs.iter().map(Input::json)),
            )
        };
        let outputs = self.outputs.iter().map(|(name, own)| ((*name).into(), own.json())).collect();
        [
            ("steps".into(), Json::from_iter(self.steps.iter().map(step))),
            ("outputs".into(), Json::Object(outputs)),
        ]
    }
}
