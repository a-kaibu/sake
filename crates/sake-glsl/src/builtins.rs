//! 組み込み関数の呼び出し。引数の型を調べて、HLSL の同じ働きの関数の呼び出しにする。

use crate::Refused;
use crate::kind::Kind;
use crate::prelude;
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
    /// `vec2`・`vec3`・`vec4`。一つの呼び出しの中では同じ型。
    Vector,
    /// `vec2`・`vec3`・`vec4`。他の引数と同じ大きさでなくてよい。
    Sized,
}

/// 答えの型。
#[derive(Clone, Copy)]
enum Answer {
    /// 引数の型。
    Same,
    /// `float`
    Float,
    /// 一つ目のベクトルの大きさの行と、二つ目の大きさの列の行列。
    Product,
    /// 引数の行列の行と列を入れ替えた行列。
    Transposed,
}

/// 組み込み関数の受ける引数の並びの組。
#[derive(Clone, Copy)]
enum Form {
    /// (T)
    One,
    /// (T, T)
    Two,
    /// (T, T, T)
    Three,
    /// (T) か (T, T)
    Arc,
    /// (T, T) か (T, float)
    Limit,
    /// (T, T, T) か (T, float, float)
    Clamped,
    /// (T, T, T) か (T, T, float)
    Mixed,
    /// (T, T) か (float, T)
    Stepped,
    /// (T, T, T) か (float, float, T)
    Smoothed,
    /// (T, T, float)
    Refracted,
    /// (vec3, vec3)
    Crossed,
    /// (M, M)
    Matrices,
    /// (M)
    Flipped,
    /// (V, V)
    Outer,
}

use Parameter::{Float, Matrix, Same, Sized, Three, Vector};

/// 形の受ける引数の並び。
const fn lists(form: Form) -> &'static [&'static [Parameter]] {
    match form {
        Form::One => &[&[Same]],
        Form::Two => &[&[Same, Same]],
        Form::Three => &[&[Same, Same, Same]],
        Form::Arc => &[&[Same], &[Same, Same]],
        Form::Limit => &[&[Same, Same], &[Same, Float]],
        Form::Clamped => &[&[Same, Same, Same], &[Same, Float, Float]],
        Form::Mixed => &[&[Same, Same, Same], &[Same, Same, Float]],
        Form::Stepped => &[&[Same, Same], &[Float, Same]],
        Form::Smoothed => &[&[Same, Same, Same], &[Float, Float, Same]],
        Form::Refracted => &[&[Same, Same, Float]],
        Form::Crossed => &[&[Three, Three]],
        Form::Matrices => &[&[Matrix, Matrix]],
        Form::Flipped => &[&[Matrix]],
        Form::Outer => &[&[Vector, Sized]],
    }
}

/// `mod` は HLSL の `fmod` と負の数の丸め方が違うので、式にする。
const MODULO: &str = "mod";

/// GLSL 1.10 の、値だけから答えの決まる関数の、HLSL の名前と形と答え。
const fn signature(name: &[u8]) -> Option<(&'static str, Form, Answer)> {
    let (called, form) = match name {
        b"radians" => ("radians", Form::One),
        b"degrees" => ("degrees", Form::One),
        b"sin" => ("sin", Form::One),
        b"cos" => ("cos", Form::One),
        b"tan" => ("tan", Form::One),
        b"asin" => ("asin", Form::One),
        b"acos" => ("acos", Form::One),
        b"atan" => ("atan", Form::Arc),
        b"pow" => ("pow", Form::Two),
        b"exp" => ("exp", Form::One),
        b"log" => ("log", Form::One),
        b"exp2" => ("exp2", Form::One),
        b"log2" => ("log2", Form::One),
        b"sqrt" => ("sqrt", Form::One),
        b"inversesqrt" => ("rsqrt", Form::One),
        b"abs" => ("abs", Form::One),
        b"sign" => ("sign", Form::One),
        b"floor" => ("floor", Form::One),
        b"ceil" => ("ceil", Form::One),
        b"fract" => ("frac", Form::One),
        b"mod" => (MODULO, Form::Limit),
        b"min" => ("min", Form::Limit),
        b"max" => ("max", Form::Limit),
        b"clamp" => ("clamp", Form::Clamped),
        b"mix" => ("lerp", Form::Mixed),
        b"step" => ("step", Form::Stepped),
        b"smoothstep" => ("smoothstep", Form::Smoothed),
        b"length" => return Some(("length", Form::One, Answer::Float)),
        b"distance" => return Some(("distance", Form::Two, Answer::Float)),
        b"dot" => return Some(("dot", Form::Two, Answer::Float)),
        b"normalize" => ("normalize", Form::One),
        b"reflect" => ("reflect", Form::Two),
        b"faceforward" => ("faceforward", Form::Three),
        b"refract" => ("refract", Form::Refracted),
        b"cross" => ("cross", Form::Crossed),
        b"matrixCompMult" => ("", Form::Matrices),
        b"transpose" => return Some(("transpose", Form::Flipped, Answer::Transposed)),
        b"outerProduct" => return Some(("", Form::Outer, Answer::Product)),
        b"dFdx" => ("ddx", Form::One),
        b"dFdy" => ("ddy", Form::One),
        b"fwidth" => ("fwidth", Form::One),
        _ => return None,
    };
    Some((called, form, Answer::Same))
}

/// `name` は版 `version` の組み込み関数の名前か。
pub(crate) const fn is_builtin(name: &[u8], version: Version) -> bool {
    signature(name).is_some() && (matches!(version, Version::V120) || !matches!(name, b"transpose" | b"outerProduct"))
}

/// `name` は画素の段だけの、画面の差の関数か。
pub(crate) const fn is_slope(name: &[u8]) -> bool {
    matches!(name, b"dFdx" | b"dFdy" | b"fwidth")
}

/// 引数の型の並び `takes` が `given` を受けるなら、引数ごとの型と、同じ型の引数の型。
fn accepted(takes: &[Parameter], given: &[Kind], version: Version) -> Option<(Vec<Kind>, Kind)> {
    if takes.len() != given.len() {
        return None;
    }
    let converted = |kind: Kind| if kind == Kind::Int && version == Version::V120 { Kind::Float } else { kind };
    // 同じ型の引数の型は、その最初のもの。
    let mut shared = None;
    for (takes, &kind) in takes.iter().zip(given) {
        if shared.is_none() && *takes != Float {
            shared = Some(converted(kind));
        }
    }
    let first = shared?;
    let mut wanted = Vec::new();
    for (takes, &kind) in takes.iter().zip(given) {
        let (target, allowed) = match takes {
            Same => (first, first.base() == Kind::Float && first.shape().is_none()),
            Float => (Kind::Float, true),
            Three => (Kind::Vec3, true),
            Matrix => (first, first.shape().is_some()),
            Vector => (first, first.base() == Kind::Float && first.shape().is_none() && first.components() > 1),
            // 大きさの自由な二つ目のベクトル。
            Sized => (converted(kind), converted(kind).base() == Kind::Float && kind.is_vector()),
        };
        if !allowed || converted(kind) != target {
            return None;
        }
        wanted.push(target);
    }
    Some((wanted, first))
}

/// 式 `value` を型 `kind` にしたもの。
fn taken(value: Expr, kind: Kind) -> Expr {
    if value.kind == kind { value } else { Expr { node: Node::Build(vec![value]), kind } }
}

/// 組み込み関数 `name` の呼び出しの式。
///
/// # Errors
///
/// 合う形が無ければ [`Refused::Invalid`]。
pub(crate) fn call(name: &[u8], parts: Vec<Expr>, version: Version) -> Result<Expr, Refused> {
    let given: Vec<Kind> = parts.iter().map(|part| part.kind).collect();
    if !is_builtin(name, version) {
        return Err(Refused::Invalid);
    }
    let (called, form, answer) = signature(name).ok_or(Refused::Invalid)?;
    let mut found = None;
    for takes in lists(form) {
        if let Some((wanted, shared)) = accepted(takes, &given, version) {
            found = Some((*takes, wanted, shared));
            break;
        }
    }
    let (takes, mut wanted, shared) = found.ok_or(Refused::Invalid)?;
    let kind = match answer {
        Answer::Same => shared,
        Answer::Float => Kind::Float,
        Answer::Product => wanted.get(1).and_then(|across| Kind::matrix(across.components(), shared.components())).ok_or(Refused::Invalid)?,
        Answer::Transposed => shared.shape().and_then(|(columns, rows)| Kind::matrix(rows, columns)).ok_or(Refused::Invalid)?,
    };
    // 同じ型の引数と並ぶ `float` の引数は、HLSL では同じ型に広げる。`refract` の比は広げない。
    if !matches!(form, Form::Refracted) {
        for (takes, wanted) in takes.iter().zip(&mut wanted) {
            if *takes == Float {
                *wanted = shared;
            }
        }
    }
    let called = if called == "atan" && parts.len() == 2 { "atan2" } else { called };
    let parts: Vec<Expr> = parts.into_iter().zip(wanted).map(|(part, kind)| taken(part, kind)).collect();
    if called == MODULO {
        return Ok(Expr { node: Node::Call(prelude::modulo(kind), parts), kind });
    }
    if matches!(form, Form::Matrices) {
        // 成分ごとの積は、HLSL では `*`。線形代数の積にしないように、呼び出しで書く。
        return Ok(Expr { node: Node::Componentwise(parts), kind });
    }
    if matches!(form, Form::Outer) {
        return Ok(Expr { node: Node::Call(prelude::outer(kind), parts), kind });
    }
    if name == b"dFdy" {
        // 窓の向きは面ごとに違うので、画素を作る側が `gl_Turned` に 1 か -1 を入れる。
        let turned = Expr { node: Node::Name("i.gl_Turned.x".to_owned()), kind: Kind::Float };
        return Ok(Expr { node: Node::Componentwise(vec![turned, Expr { node: Node::Call(called.to_owned(), parts), kind }]), kind });
    }
    let node = Node::Call(called.to_owned(), parts);
    // HLSL の `sign` の答えは整数。
    Ok(if called == "sign" { Expr { node: Node::Build(vec![Expr { node, kind: Kind::Int }]), kind } } else { Expr { node, kind } })
}
