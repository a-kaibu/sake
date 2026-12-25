//! 数の組み込み関数。

use crate::kinds::{Scalar, Shape};
use crate::overload::{ALL, Answer, DOUBLE, EVERY, Entry, FULL, Form, INT, REAL, Slot, UINT, WHOLE, WIDE, WORD};

/// 形の自由な小数。
const R: Slot = Slot::In(REAL, Form::Any);
/// 形の自由な数。
const N: Slot = Slot::In(ALL, Form::Any);
/// 並びの小数。
const LINE: Slot = Slot::In(REAL, Form::Line);
/// 1つの uint。
const U: Slot = Slot::In(UINT, Form::One);
/// 3 個の小数の並び。
const R3: Slot = Slot::In(REAL, Form::Exact(3));
/// 1 個の int の並び。
const I1: Slot = Slot::In(INT, Form::Exact(1));
/// 2 個の int の並び。
const I2: Slot = Slot::In(INT, Form::Exact(2));

/// 数の組み込み関数。
pub(crate) static PLAIN: [Entry; 97] = [
    Entry { name: "abort", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "abs", answer: Answer::Like, overloads: &[&[N]] },
    Entry { name: "acos", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "all", answer: Answer::Fixed(Scalar::Bool, Shape::One), overloads: &[&[Slot::In(EVERY, Form::Any)]] },
    Entry { name: "AllMemoryBarrier", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "AllMemoryBarrierWithGroupSync", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "any", answer: Answer::Fixed(Scalar::Bool, Shape::One), overloads: &[&[Slot::In(EVERY, Form::Any)]] },
    Entry { name: "asdouble", answer: Answer::To(Scalar::Double), overloads: &[
        &[Slot::Same(UINT, Form::Any), Slot::Same(UINT, Form::Any)],
    ] },
    Entry { name: "asfloat", answer: Answer::To(Scalar::Float), overloads: &[&[Slot::Same(WORD, Form::Any)]] },
    Entry { name: "asin", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "asint", answer: Answer::To(Scalar::Int), overloads: &[&[Slot::Same(WORD, Form::Any)]] },
    Entry { name: "asuint", answer: Answer::Bits, overloads: &[
        &[Slot::In(DOUBLE, Form::Any), Slot::Out(UINT, Form::Any, "x"), Slot::Out(UINT, Form::Any, "y")],
        &[Slot::Same(WORD, Form::Any)],
    ] },
    Entry { name: "atan", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "atan2", answer: Answer::Like, overloads: &[&[R, R]] },
    Entry { name: "ceil", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "CheckAccessFullyMapped", answer: Answer::Fixed(Scalar::Bool, Shape::One), overloads: &[&[Slot::Same(UINT, Form::One)]] },
    Entry { name: "clamp", answer: Answer::Like, overloads: &[&[N, N, N]] },
    Entry { name: "clip", answer: Answer::Void, overloads: &[&[Slot::In(FULL, Form::Any)]] },
    Entry { name: "cos", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "cosh", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "countbits", answer: Answer::To(Scalar::Uint), overloads: &[&[Slot::In(UINT, Form::Any)]] },
    Entry { name: "cross", answer: Answer::Wide(3), overloads: &[&[R3, R3]] },
    Entry { name: "D3DCOLORtoUBYTE4", answer: Answer::Fixed(Scalar::Int, Shape::Vector(4)), overloads: &[
        &[Slot::In(FULL, Form::Exact(4))],
    ] },
    Entry { name: "ddx", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "ddx_coarse", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "ddx_fine", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "ddy", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "ddy_coarse", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "ddy_fine", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "degrees", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "determinant", answer: Answer::Single, overloads: &[&[Slot::In(REAL, Form::Square)]] },
    Entry { name: "DeviceMemoryBarrier", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "DeviceMemoryBarrierWithGroupSync", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "distance", answer: Answer::Single, overloads: &[&[LINE, LINE]] },
    Entry { name: "dot", answer: Answer::Single, overloads: &[&[Slot::In(ALL, Form::Line), Slot::In(ALL, Form::Line)]] },
    Entry { name: "dst", answer: Answer::Wide(4), overloads: &[&[Slot::In(ALL, Form::Exact(4)), Slot::In(ALL, Form::Exact(4))]] },
    Entry { name: "errorf", answer: Answer::Void, overloads: &[&[Slot::Text, Slot::Rest]] },
    Entry { name: "EvaluateAttributeAtSample", answer: Answer::Like, overloads: &[&[N, U]] },
    Entry { name: "EvaluateAttributeCentroid", answer: Answer::Like, overloads: &[&[N]] },
    Entry { name: "EvaluateAttributeSnapped", answer: Answer::Like, overloads: &[&[N, I2]] },
    Entry { name: "exp", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "exp2", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "f16tof32", answer: Answer::Flat(Scalar::Float), overloads: &[&[Slot::In(UINT, Form::Any)]] },
    Entry { name: "f32tof16", answer: Answer::Flat(Scalar::Uint), overloads: &[&[R]] },
    Entry { name: "faceforward", answer: Answer::Like, overloads: &[&[LINE, LINE, LINE]] },
    Entry { name: "firstbithigh", answer: Answer::To(Scalar::Uint), overloads: &[&[Slot::In(WHOLE, Form::Any)]] },
    Entry { name: "firstbitlow", answer: Answer::To(Scalar::Uint), overloads: &[&[Slot::In(UINT, Form::Any)]] },
    Entry { name: "floor", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "fma", answer: Answer::Like, overloads: &[
        &[Slot::Mixed(DOUBLE, Form::Any), Slot::Mixed(DOUBLE, Form::Any), Slot::Mixed(DOUBLE, Form::Any)],
    ] },
    Entry { name: "fmod", answer: Answer::Like, overloads: &[&[R, R]] },
    Entry { name: "frac", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "frexp", answer: Answer::Like, overloads: &[&[Slot::In(FULL, Form::Any), Slot::Out(FULL, Form::Any, "exp")]] },
    Entry { name: "fwidth", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "GetRenderTargetSampleCount", answer: Answer::Fixed(Scalar::Uint, Shape::Vector(1)), overloads: &[&[]] },
    Entry { name: "GetRenderTargetSamplePosition", answer: Answer::Fixed(Scalar::Float, Shape::Vector(2)), overloads: &[&[I1]] },
    Entry { name: "GroupMemoryBarrier", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "GroupMemoryBarrierWithGroupSync", answer: Answer::Void, overloads: &[&[]] },
    Entry { name: "isfinite", answer: Answer::To(Scalar::Bool), overloads: &[&[Slot::In(FULL, Form::Any)]] },
    Entry { name: "isinf", answer: Answer::To(Scalar::Bool), overloads: &[&[Slot::In(FULL, Form::Any)]] },
    Entry { name: "isnan", answer: Answer::To(Scalar::Bool), overloads: &[&[Slot::In(FULL, Form::Any)]] },
    Entry { name: "ldexp", answer: Answer::Like, overloads: &[&[R, R]] },
    Entry { name: "length", answer: Answer::Single, overloads: &[&[LINE]] },
    Entry { name: "lerp", answer: Answer::Like, overloads: &[&[R, R, R]] },
    Entry { name: "lit", answer: Answer::Wide(4), overloads: &[
        &[Slot::In(REAL, Form::One), Slot::In(REAL, Form::One), Slot::In(REAL, Form::One)],
    ] },
    Entry { name: "log", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "log10", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "log2", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "mad", answer: Answer::Like, overloads: &[&[N, N, N]] },
    Entry { name: "max", answer: Answer::Like, overloads: &[&[N, N]] },
    Entry { name: "min", answer: Answer::Like, overloads: &[&[N, N]] },
    Entry { name: "modf", answer: Answer::Like, overloads: &[&[R, Slot::Out(REAL, Form::Any, "ip")]] },
    Entry { name: "msad4", answer: Answer::Fixed(Scalar::Uint, Shape::Vector(4)), overloads: &[
        &[U, Slot::In(UINT, Form::Exact(2)), Slot::In(UINT, Form::Exact(4))],
    ] },
    Entry { name: "mul", answer: Answer::Product, overloads: &[&[N, N]] },
    Entry { name: "noise", answer: Answer::Single, overloads: &[&[LINE]] },
    Entry { name: "normalize", answer: Answer::Like, overloads: &[&[LINE]] },
    Entry { name: "pow", answer: Answer::Like, overloads: &[&[R, R]] },
    Entry { name: "printf", answer: Answer::Void, overloads: &[&[Slot::Text, Slot::Rest]] },
    Entry { name: "radians", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "rcp", answer: Answer::Like, overloads: &[&[Slot::In(WIDE, Form::Any)]] },
    Entry { name: "reflect", answer: Answer::Like, overloads: &[&[LINE, LINE]] },
    Entry { name: "refract", answer: Answer::Like, overloads: &[&[LINE, LINE, Slot::In(FULL, Form::Loose)]] },
    Entry { name: "reversebits", answer: Answer::To(Scalar::Uint), overloads: &[&[Slot::In(UINT, Form::Any)]] },
    Entry { name: "round", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "rsqrt", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "saturate", answer: Answer::Like, overloads: &[&[Slot::In(WIDE, Form::Any)]] },
    Entry { name: "sign", answer: Answer::To(Scalar::Int), overloads: &[&[N]] },
    Entry { name: "sin", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "sincos", answer: Answer::Void, overloads: &[&[R, Slot::Out(REAL, Form::Any, "s"), Slot::Out(REAL, Form::Any, "c")]] },
    Entry { name: "sinh", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "smoothstep", answer: Answer::Like, overloads: &[&[R, R, R]] },
    Entry { name: "sqrt", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "step", answer: Answer::Like, overloads: &[&[R, R]] },
    Entry { name: "tan", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "tanh", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "transpose", answer: Answer::Flip, overloads: &[&[Slot::In(EVERY, Form::Grid)]] },
    Entry { name: "trunc", answer: Answer::Like, overloads: &[&[R]] },
    Entry { name: "NonUniformResourceIndex", answer: Answer::Like, overloads: &[&[Slot::In(EVERY, Form::Any)]] },
];
