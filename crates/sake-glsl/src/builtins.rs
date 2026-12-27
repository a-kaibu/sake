//! 組み込み関数の呼び出し。引数の型を調べて、HLSL の同じ働きの関数の呼び出しにする。

use crate::Refused;
use crate::kind::{Kind, Operator};
use crate::tokens::Version;
use crate::tree::{Expr, Node};

/// 引数の型の決まり。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parameter {
    /// `float` か `vec2`・`vec3`・`vec4`。一つの呼び出しの中では同じ型。
    Same,
    /// `float`
    Float,
    /// `vec3`
    Three,
    /// 行列。一つの呼び出しの中では同じ型。
    Matrix,
}

/// 答えの型。
#[derive(Clone, Copy)]
enum Answer {
    /// 引数の型。
    Same,
    /// `float`
    Float,
}

/// 組み込み関数の一つの形。
struct Signature {
    name: &'static [u8],
    /// HLSL の名前。
    called: &'static str,
    takes: &'static [Parameter],
    gives: Answer,
}

const fn form(name: &'static [u8], called: &'static str, takes: &'static [Parameter], gives: Answer) -> Signature {
    Signature { name, called, takes, gives }
}

use Answer as Gives;
use Parameter::{Float, Matrix, Same, Three};

const ONE: &[Parameter] = &[Same];
const TWO: &[Parameter] = &[Same, Same];
const ALL: &[Parameter] = &[Same, Same, Same];

/// `mod` は HLSL の `fmod` と負の数の丸め方が違うので、式にする。
const MODULO: &str = "mod";

/// GLSL 1.10 の、値だけから答えの決まる関数。
const SIGNATURES: [Signature; 41] = [
    form(b"radians", "radians", ONE, Gives::Same),
    form(b"degrees", "degrees", ONE, Gives::Same),
    form(b"asin", "asin", ONE, Gives::Same),
    form(b"acos", "acos", ONE, Gives::Same),
    form(b"atan", "atan", ONE, Gives::Same),
    form(b"atan", "atan2", TWO, Gives::Same),
    form(b"pow", "pow", TWO, Gives::Same),
    form(b"exp", "exp", ONE, Gives::Same),
    form(b"log", "log", ONE, Gives::Same),
    form(b"exp2", "exp2", ONE, Gives::Same),
    form(b"log2", "log2", ONE, Gives::Same),
    form(b"sqrt", "sqrt", ONE, Gives::Same),
    form(b"inversesqrt", "rsqrt", ONE, Gives::Same),
    form(b"abs", "abs", ONE, Gives::Same),
    form(b"sign", "sign", ONE, Gives::Same),
    form(b"floor", "floor", ONE, Gives::Same),
    form(b"ceil", "ceil", ONE, Gives::Same),
    form(b"fract", "frac", ONE, Gives::Same),
    form(b"mod", MODULO, TWO, Gives::Same),
    form(b"mod", MODULO, &[Same, Float], Gives::Same),
    form(b"min", "min", TWO, Gives::Same),
    form(b"min", "min", &[Same, Float], Gives::Same),
    form(b"max", "max", TWO, Gives::Same),
    form(b"max", "max", &[Same, Float], Gives::Same),
    form(b"clamp", "clamp", ALL, Gives::Same),
    form(b"clamp", "clamp", &[Same, Float, Float], Gives::Same),
    form(b"mix", "lerp", ALL, Gives::Same),
    form(b"mix", "lerp", &[Same, Same, Float], Gives::Same),
    form(b"step", "step", TWO, Gives::Same),
    form(b"step", "step", &[Float, Same], Gives::Same),
    form(b"smoothstep", "smoothstep", ALL, Gives::Same),
    form(b"smoothstep", "smoothstep", &[Float, Float, Same], Gives::Same),
    form(b"length", "length", ONE, Gives::Float),
    form(b"distance", "distance", TWO, Gives::Float),
    form(b"dot", "dot", TWO, Gives::Float),
    form(b"normalize", "normalize", ONE, Gives::Same),
    form(b"reflect", "reflect", TWO, Gives::Same),
    form(b"faceforward", "faceforward", ALL, Gives::Same),
    form(b"refract", "refract", &[Same, Same, Float], Gives::Same),
    form(b"cross", "cross", &[Three, Three], Gives::Same),
    form(b"matrixCompMult", "", &[Matrix, Matrix], Gives::Same),
];

/// `name` は組み込み関数の名前か。
pub(crate) fn is_builtin(name: &[u8]) -> bool {
    for signature in &SIGNATURES {
        if signature.name == name {
            return true;
        }
    }
    false
}

/// `name` の形のうち、引数の型 `given` を受ける最初のものと、その引数ごとの型と答えの型。
fn matched(name: &[u8], given: &[Kind], version: Version) -> Option<(&'static Signature, Vec<Kind>, Kind)> {
    for signature in &SIGNATURES {
        if signature.name != name {
            continue;
        }
        if let Some((wanted, answer)) = signature.accepts(given, version) {
            return Some((signature, wanted, answer));
        }
    }
    None
}

impl Signature {
    /// この形の引数ごとの型。合わなければ `None`。
    fn accepts(&self, given: &[Kind], version: Version) -> Option<(Vec<Kind>, Kind)> {
        if self.takes.len() != given.len() {
            return None;
        }
        let converted = |kind: Kind| if kind == Kind::Int && version == Version::V120 { Kind::Float } else { kind };
        // 同じ型の引数の型は、その最初のもの。
        let first = self.takes.iter().zip(given).find(|(takes, _)| matches!(takes, Same | Three | Matrix)).map(|(_, &kind)| converted(kind))?;
        let mut wanted = Vec::new();
        for (takes, &kind) in self.takes.iter().zip(given) {
            let (target, allowed) = match takes {
                Same => (first, first == Kind::Float || first.is_vector()),
                Float => (Kind::Float, true),
                Three => (Kind::Vec3, true),
                Matrix => (first, first.order().is_some()),
            };
            if !allowed || converted(kind) != target {
                return None;
            }
            wanted.push(target);
        }
        let answer = match self.gives {
            Gives::Same => first,
            Gives::Float => Kind::Float,
        };
        // 同じ型の引数と並ぶ `float` の引数は、HLSL では同じ型に広げる。
        let spread = |(takes, target): (&Parameter, Kind)| if *takes == Float && self.name != b"refract" { first } else { target };
        Some((self.takes.iter().zip(wanted).map(spread).collect(), answer))
    }
}

/// 式 `value` を型 `kind` にしたもの。
fn taken(value: Expr, kind: Kind) -> Expr {
    if value.kind == kind { value } else { Expr { node: Node::Build(vec![value]), kind } }
}

fn binary(operator: Operator, left: Expr, right: Expr) -> Expr {
    let kind = left.kind;
    Expr { node: Node::Binary(operator, Box::new(left), Box::new(right)), kind }
}

/// 組み込み関数 `name` の呼び出しの式。
///
/// # Errors
///
/// 合う形が無ければ [`Refused::Invalid`]。
pub(crate) fn call(name: &[u8], parts: Vec<Expr>, version: Version) -> Result<Expr, Refused> {
    let given: Vec<Kind> = parts.iter().map(|part| part.kind).collect();
    let (signature, wanted, kind) = matched(name, &given, version).ok_or(Refused::Invalid)?;
    let mut parts: Vec<Expr> = parts.into_iter().zip(wanted).map(|(part, kind)| taken(part, kind)).collect();
    if signature.called == MODULO {
        let (Some(divisor), Some(value)) = (parts.pop(), parts.pop()) else { return Err(Refused::Invalid) };
        let quotient = binary(Operator::Divide, value.clone(), divisor.clone());
        let whole = Expr { node: Node::Call("floor", vec![quotient]), kind };
        return Ok(binary(Operator::Subtract, value, binary(Operator::Multiply, divisor, whole)));
    }
    if signature.takes.first() == Some(&Matrix) {
        // 成分ごとの積は、HLSL では `*`。線形代数の積にしないように、呼び出しで書く。
        return Ok(Expr { node: Node::Componentwise(parts), kind });
    }
    let node = Node::Call(signature.called, parts);
    // HLSL の `sign` の答えは整数。
    Ok(if signature.called == "sign" { Expr { node: Node::Build(vec![Expr { node, kind: Kind::Int }]), kind } } else { Expr { node, kind } })
}
