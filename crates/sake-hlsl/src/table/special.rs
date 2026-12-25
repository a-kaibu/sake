//! テクスチャ・分割・割り込まれない演算の組み込み関数。

use crate::kinds::{Class, Scalar, Shape};
use crate::overload::{Answer, Entry, FULL, Form, REAL, Slot, UINT, WHOLE, WORD};

/// 1つの uint。
const U: Slot = Slot::In(UINT, Form::One);
/// 1 個の小数の並び。
const R1: Slot = Slot::In(REAL, Form::Exact(1));
/// 2 個の小数の並び。
const R2: Slot = Slot::In(REAL, Form::Exact(2));
/// 3 個の小数の並び。
const R3: Slot = Slot::In(REAL, Form::Exact(3));
/// 4 個の小数の並び。
const R4: Slot = Slot::In(REAL, Form::Exact(4));

/// テクスチャ・分割・割り込まれない演算の組み込み関数。
pub(crate) static SPECIAL: [Entry; 39] = [
    Entry { name: "InterlockedAdd", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), U],
        &[Slot::In(WHOLE, Form::One), U, Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "InterlockedAnd", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), U],
        &[Slot::In(WHOLE, Form::One), U, Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "InterlockedCompareExchange", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), U, U, Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "InterlockedCompareStore", answer: Answer::Void, overloads: &[&[Slot::In(WHOLE, Form::One), U, U]] },
    Entry { name: "InterlockedExchange", answer: Answer::Void, overloads: &[
        &[Slot::In(WORD, Form::One), Slot::In(WORD, Form::One), Slot::Out(WORD, Form::One, "original")],
    ] },
    Entry { name: "InterlockedMax", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), Slot::In(WHOLE, Form::One)],
        &[Slot::In(WHOLE, Form::One), Slot::In(WHOLE, Form::One), Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "InterlockedMin", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), Slot::In(WHOLE, Form::One)],
        &[Slot::In(WHOLE, Form::One), Slot::In(WHOLE, Form::One), Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "InterlockedOr", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), U],
        &[Slot::In(WHOLE, Form::One), U, Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "InterlockedXor", answer: Answer::Void, overloads: &[
        &[Slot::In(WHOLE, Form::One), U],
        &[Slot::In(WHOLE, Form::One), U, Slot::Out(WHOLE, Form::One, "original")],
    ] },
    Entry { name: "Process2DQuadTessFactorsAvg", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(4)), Slot::In(FULL, Form::Exact(2)), Slot::Out(FULL, Form::Exact(4), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(2), "RoundedInsideFactors"), Slot::Out(FULL, Form::Exact(2), "UnroundedInsideFactors")],
    ] },
    Entry { name: "Process2DQuadTessFactorsMax", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(4)), Slot::In(FULL, Form::Exact(2)), Slot::Out(FULL, Form::Exact(4), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(2), "RoundedInsideFactors"), Slot::Out(FULL, Form::Exact(2), "UnroundedInsideFactors")],
    ] },
    Entry { name: "Process2DQuadTessFactorsMin", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(4)), Slot::In(FULL, Form::Exact(2)), Slot::Out(FULL, Form::Exact(4), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(2), "RoundedInsideFactors"), Slot::Out(FULL, Form::Exact(2), "UnroundedInsideFactors")],
    ] },
    Entry { name: "ProcessIsolineTessFactors", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(1)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(1), "RoundedDetailFactorr"), Slot::Out(FULL, Form::Exact(1), "RoundedDensityFactor")],
    ] },
    Entry { name: "ProcessQuadTessFactorsAvg", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(4)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(4), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(2), "RoundedInsideFactors"), Slot::Out(FULL, Form::Exact(2), "UnroundedInsideFactors")],
    ] },
    Entry { name: "ProcessQuadTessFactorsMax", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(4)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(4), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(2), "RoundedInsideFactors"), Slot::Out(FULL, Form::Exact(2), "UnroundedInsideFactors")],
    ] },
    Entry { name: "ProcessQuadTessFactorsMin", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(4)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(4), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(2), "RoundedInsideFactors"), Slot::Out(FULL, Form::Exact(2), "UnroundedInsideFactors")],
    ] },
    Entry { name: "ProcessTriTessFactorsAvg", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(3)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(3), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(1), "RoundedInsideFactor"), Slot::Out(FULL, Form::Exact(1), "UnroundedInsideFactor")],
    ] },
    Entry { name: "ProcessTriTessFactorsMax", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(3)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(3), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(1), "RoundedInsideFactor"), Slot::Out(FULL, Form::Exact(1), "UnroundedInsideFactor")],
    ] },
    Entry { name: "ProcessTriTessFactorsMin", answer: Answer::Void, overloads: &[
        &[Slot::In(FULL, Form::Exact(3)), Slot::In(FULL, Form::Exact(1)), Slot::Out(FULL, Form::Exact(3), "RoundedEdgeFactors"), Slot::Out(FULL, Form::Exact(1), "RoundedInsideFactor"), Slot::Out(FULL, Form::Exact(1), "UnroundedInsideFactor")],
    ] },
    Entry { name: "tex1D", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::Sampler1), Slot::In(REAL, Form::One)],
        &[Slot::Object(Class::Sampler1), R1, R1, R1],
    ] },
    Entry { name: "tex1Dbias", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler1), R4]] },
    Entry { name: "tex1Dgrad", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::Sampler1), R1, R1, R1],
    ] },
    Entry { name: "tex1Dlod", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler1), R4]] },
    Entry { name: "tex1Dproj", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler1), R4]] },
    Entry { name: "tex2D", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::Sampler2), R2],
        &[Slot::Object(Class::Sampler2), R2, R2, R2],
    ] },
    Entry { name: "tex2Dbias", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler2), R4]] },
    Entry { name: "tex2Dgrad", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::Sampler2), R2, R2, R2],
    ] },
    Entry { name: "tex2Dlod", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler2), R4]] },
    Entry { name: "tex2Dproj", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler2), R4]] },
    Entry { name: "tex3D", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::Sampler3), R3],
        &[Slot::Object(Class::Sampler3), R3, R3, R3],
    ] },
    Entry { name: "tex3Dbias", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler3), R4]] },
    Entry { name: "tex3Dgrad", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::Sampler3), R3, R3, R3],
    ] },
    Entry { name: "tex3Dlod", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler3), R4]] },
    Entry { name: "tex3Dproj", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[&[Slot::Object(Class::Sampler3), R4]] },
    Entry { name: "texCUBE", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::SamplerCube), R3],
        &[Slot::Object(Class::SamplerCube), R3, R3, R3],
    ] },
    Entry { name: "texCUBEbias", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::SamplerCube), R4],
    ] },
    Entry { name: "texCUBEgrad", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::SamplerCube), R3, R3, R3],
    ] },
    Entry { name: "texCUBElod", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::SamplerCube), R4],
    ] },
    Entry { name: "texCUBEproj", answer: Answer::Fixed(Scalar::Float, Shape::Vector(4)), overloads: &[
        &[Slot::Object(Class::SamplerCube), R4],
    ] },
];
