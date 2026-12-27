//! 標本を取るメソッド。

use crate::kinds::{Class, Scalar, Shape};
use crate::overload::{Answer, Entry, Form, INT, REAL, Slot, UINT};
mod plane;
mod solid;
pub(crate) use plane::PLANE;
pub(crate) use solid::SOLID;

/// SamplerState
const SAMPLER: Slot = Slot::Object(Class::Sampler);
/// SamplerComparisonState
const COMPARISON: Slot = Slot::Object(Class::Comparison);
/// 読めたかどうかの答え。
const STATUS: Slot = Slot::Out(UINT, Form::One, "status");
/// 1 個の小数の並び。
const R1: Slot = Slot::In(REAL, Form::Exact(1));
/// 2 個の小数の並び。
const R2: Slot = Slot::In(REAL, Form::Exact(2));
/// 3 個の小数の並び。
const R3: Slot = Slot::In(REAL, Form::Exact(3));
/// 4 個の小数の並び。
const R4: Slot = Slot::In(REAL, Form::Exact(4));
/// 1 個の int の並び。
const I1: Slot = Slot::In(INT, Form::Exact(1));
/// 2 個の int の並び。
const I2: Slot = Slot::In(INT, Form::Exact(2));
/// 3 個の int の並び。
const I3: Slot = Slot::In(INT, Form::Exact(3));

/// 1 次元のテクスチャの、標本を取るメソッド。
pub(crate) static LINE: [(&[Class], Entry); 15] = [
    (&[Class::Texture1], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R1],
        &[SAMPLER, R1, I1],
        &[SAMPLER, R1, I1, R1],
        &[SAMPLER, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R1, R1],
        &[SAMPLER, R1, R1, I1],
        &[SAMPLER, R1, R1, I1, R1],
        &[SAMPLER, R1, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1], Entry { name: "SampleCmp", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R1, R1],
        &[COMPARISON, R1, R1, I1],
        &[COMPARISON, R1, R1, I1, R1],
        &[COMPARISON, R1, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1], Entry { name: "SampleCmpLevelZero", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R1, R1],
        &[COMPARISON, R1, R1, I1],
        &[COMPARISON, R1, R1, I1, STATUS],
    ] }),
    (&[Class::Texture1], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R1, R1, R1],
        &[SAMPLER, R1, R1, R1, I1],
        &[SAMPLER, R1, R1, R1, I1, R1],
        &[SAMPLER, R1, R1, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[
        &[SAMPLER, R1, R1],
        &[SAMPLER, R1, R1, I1],
        &[SAMPLER, R1, R1, I1, STATUS],
    ] }),
    (&[Class::Texture1], Entry { name: "CalculateLevelOfDetail", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[Slot::Object(Class::Sampler1), R1],
    ] }),
    (&[Class::Texture1, Class::Texture1Array], Entry { name: "CalculateLevelOfDetailUnclamped", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[SAMPLER, R1],
    ] }),
    (&[Class::Texture1Array], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2],
        &[SAMPLER, R2, I1],
        &[SAMPLER, R2, I1, R1],
        &[SAMPLER, R2, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1Array], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2, R1],
        &[SAMPLER, R2, R1, I1],
        &[SAMPLER, R2, R1, I1, R1],
        &[SAMPLER, R2, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1Array], Entry { name: "SampleCmp", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I1],
        &[COMPARISON, R2, R1, I1, R1],
        &[COMPARISON, R2, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1Array], Entry { name: "SampleCmpLevelZero", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I1],
        &[COMPARISON, R2, R1, I1, STATUS],
    ] }),
    (&[Class::Texture1Array], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2, R1, R1],
        &[SAMPLER, R2, R1, R1, I1],
        &[SAMPLER, R2, R1, R1, I1, R1],
        &[SAMPLER, R2, R1, R1, I1, R1, STATUS],
    ] }),
    (&[Class::Texture1Array], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2, R1],
        &[SAMPLER, R2, R1, I1],
        &[SAMPLER, R2, R1, I1, STATUS],
    ] }),
    (&[Class::Texture1Array], Entry { name: "CalculateLevelOfDetail", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[SAMPLER, R1],
    ] }),
];
