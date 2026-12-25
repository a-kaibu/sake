//! 標本を取るメソッド。

use crate::kinds::{Class, Scalar, Shape};
use crate::overload::{Answer, Entry, Form, INT, REAL, Slot, UINT};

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

/// 標本を取るメソッド。
pub(crate) static TEXTURES: [(&[Class], Entry); 87] = [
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
    (&[Class::Texture2], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2],
        &[SAMPLER, R2, I2],
        &[SAMPLER, R2, I2, R1],
        &[SAMPLER, R2, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2, R1],
        &[SAMPLER, R2, R1, I2],
        &[SAMPLER, R2, R1, I2, R1],
        &[SAMPLER, R2, R1, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "SampleCmp", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, R1],
        &[COMPARISON, R2, R1, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "SampleCmpLevelZero", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2, R2, R2],
        &[SAMPLER, R2, R2, R2, I2],
        &[SAMPLER, R2, R2, R2, I2, R1],
        &[SAMPLER, R2, R2, R2, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[
        &[SAMPLER, R2, R1],
        &[SAMPLER, R2, R1, I2],
        &[SAMPLER, R2, R1, I2, STATUS],
    ] }),
    (&[Class::Texture2, Class::Texture2Array], Entry { name: "CalculateLevelOfDetail", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[SAMPLER, R2],
    ] }),
    (&[Class::Texture2, Class::Texture2Array], Entry { name: "CalculateLevelOfDetailUnclamped", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[SAMPLER, R2],
    ] }),
    (&[Class::Texture2], Entry { name: "Gather", answer: Answer::Four, overloads: &[
        &[SAMPLER, R2],
        &[SAMPLER, R2, I2],
        &[SAMPLER, R2, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherRed", answer: Answer::Four, overloads: &[
        &[SAMPLER, R2],
        &[SAMPLER, R2, I2],
        &[SAMPLER, R2, I2, I2, I2, I2],
        &[SAMPLER, R2, I2, STATUS],
        &[SAMPLER, R2, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherGreen", answer: Answer::Four, overloads: &[
        &[SAMPLER, R2],
        &[SAMPLER, R2, I2],
        &[SAMPLER, R2, I2, I2, I2, I2],
        &[SAMPLER, R2, I2, STATUS],
        &[SAMPLER, R2, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherBlue", answer: Answer::Four, overloads: &[
        &[SAMPLER, R2, I2, I2, I2, I2],
        &[SAMPLER, R2, I2, STATUS],
        &[SAMPLER, R2, I2, I2, I2, I2, STATUS],
        &[SAMPLER, R2],
        &[SAMPLER, R2, I2],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherAlpha", answer: Answer::Four, overloads: &[
        &[SAMPLER, R2],
        &[SAMPLER, R2, I2],
        &[SAMPLER, R2, I2, STATUS],
        &[SAMPLER, R2, I2, I2, I2, I2, STATUS],
        &[SAMPLER, R2, I2, I2, I2, I2],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherCmp", answer: Answer::Four, overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherCmpRed", answer: Answer::Four, overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, I2, I2, I2],
        &[COMPARISON, R2, R1, I2, STATUS],
        &[COMPARISON, R2, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherCmpGreen", answer: Answer::Four, overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, I2, I2, I2],
        &[COMPARISON, R2, R1, I2, STATUS],
        &[COMPARISON, R2, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherCmpBlue", answer: Answer::Four, overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, I2, I2, I2],
        &[COMPARISON, R2, R1, I2, STATUS],
        &[COMPARISON, R2, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2], Entry { name: "GatherCmpAlpha", answer: Answer::Four, overloads: &[
        &[COMPARISON, R2, R1],
        &[COMPARISON, R2, R1, I2],
        &[COMPARISON, R2, R1, I2, I2, I2, I2],
        &[COMPARISON, R2, R1, I2, STATUS],
        &[COMPARISON, R2, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, I2],
        &[SAMPLER, R3, I2, R1],
        &[SAMPLER, R3, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R1],
        &[SAMPLER, R3, R1, I2],
        &[SAMPLER, R3, R1, I2, R1],
        &[SAMPLER, R3, R1, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "SampleCmp", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, R1],
        &[COMPARISON, R3, R1, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "SampleCmpLevelZero", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R2, R2],
        &[SAMPLER, R3, R2, R2, I2],
        &[SAMPLER, R3, R2, R2, I2, R1],
        &[SAMPLER, R3, R2, R2, I2, R1, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R1],
        &[SAMPLER, R3, R1, I2],
        &[SAMPLER, R3, R1, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "Gather", answer: Answer::Four, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, I2],
        &[SAMPLER, R3, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherRed", answer: Answer::Four, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, I2],
        &[SAMPLER, R3, I2, I2, I2, I2],
        &[SAMPLER, R3, I2, STATUS],
        &[SAMPLER, R3, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherGreen", answer: Answer::Four, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, I2],
        &[SAMPLER, R3, I2, I2, I2, I2],
        &[SAMPLER, R3, I2, STATUS],
        &[SAMPLER, R3, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherBlue", answer: Answer::Four, overloads: &[
        &[SAMPLER, R3, I2, I2, I2, I2],
        &[SAMPLER, R3, I2, STATUS],
        &[SAMPLER, R3, I2, I2, I2, I2, STATUS],
        &[SAMPLER, R3],
        &[SAMPLER, R3, I2],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherAlpha", answer: Answer::Four, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, I2],
        &[SAMPLER, R3, I2, STATUS],
        &[SAMPLER, R3, I2, I2, I2, I2, STATUS],
        &[SAMPLER, R3, I2, I2, I2, I2],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherCmp", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherCmpRed", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, I2, I2, I2],
        &[COMPARISON, R3, R1, I2, STATUS],
        &[COMPARISON, R3, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherCmpGreen", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, I2, I2, I2],
        &[COMPARISON, R3, R1, I2, STATUS],
        &[COMPARISON, R3, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherCmpBlue", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, I2, I2, I2],
        &[COMPARISON, R3, R1, I2, STATUS],
        &[COMPARISON, R3, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture2Array], Entry { name: "GatherCmpAlpha", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, I2],
        &[COMPARISON, R3, R1, I2, I2, I2, I2],
        &[COMPARISON, R3, R1, I2, STATUS],
        &[COMPARISON, R3, R1, I2, I2, I2, I2, STATUS],
    ] }),
    (&[Class::Texture3], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, I3],
        &[SAMPLER, R3, I3, R1],
        &[SAMPLER, R3, I3, R1, STATUS],
    ] }),
    (&[Class::Texture3], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R1],
        &[SAMPLER, R3, R1, I3],
        &[SAMPLER, R3, R1, I3, R1],
        &[SAMPLER, R3, R1, I3, R1, STATUS],
    ] }),
    (&[Class::Texture3], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R3, R3],
        &[SAMPLER, R3, R3, R3, I3],
        &[SAMPLER, R3, R3, R3, I3, R1],
        &[SAMPLER, R3, R3, R3, I3, R1, STATUS],
    ] }),
    (&[Class::Texture3], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R1],
        &[SAMPLER, R3, R1, I3],
        &[SAMPLER, R3, R1, I3, STATUS],
    ] }),
    (&[Class::Texture3, Class::Cube, Class::CubeArray], Entry { name: "CalculateLevelOfDetail", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[SAMPLER, R3],
    ] }),
    (&[Class::Texture3, Class::Cube, Class::CubeArray], Entry { name: "CalculateLevelOfDetailUnclamped", answer: Answer::Fixed(Scalar::Float, Shape::Vector(1)), overloads: &[
        &[SAMPLER, R3],
    ] }),
    (&[Class::Cube], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3],
        &[SAMPLER, R3, R1],
        &[SAMPLER, R3, R1, STATUS],
    ] }),
    (&[Class::Cube], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R1],
        &[SAMPLER, R3, R1, R1],
        &[SAMPLER, R3, R1, R1, STATUS],
    ] }),
    (&[Class::Cube], Entry { name: "SampleCmp", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R3, Slot::In(REAL, Form::One)],
        &[COMPARISON, R3, R1, R1],
        &[COMPARISON, R3, R1, R1, STATUS],
    ] }),
    (&[Class::Cube], Entry { name: "SampleCmpLevelZero", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R3, Slot::In(REAL, Form::One)],
        &[COMPARISON, R3, R1, STATUS],
    ] }),
    (&[Class::Cube], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R3, R3, R3],
        &[SAMPLER, R3, R3, R3, R1],
        &[SAMPLER, R3, R3, R3, R1, STATUS],
    ] }),
    (&[Class::Cube], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[&[SAMPLER, R3, R1], &[SAMPLER, R3, R1, STATUS]] }),
    (&[Class::Cube], Entry { name: "Gather", answer: Answer::Four, overloads: &[&[SAMPLER, R3], &[SAMPLER, R3, STATUS]] }),
    (&[Class::Cube], Entry { name: "GatherRed", answer: Answer::Four, overloads: &[&[SAMPLER, R3], &[SAMPLER, R3, STATUS]] }),
    (&[Class::Cube], Entry { name: "GatherGreen", answer: Answer::Four, overloads: &[&[SAMPLER, R3], &[SAMPLER, R3, STATUS]] }),
    (&[Class::Cube], Entry { name: "GatherBlue", answer: Answer::Four, overloads: &[&[SAMPLER, R3, STATUS], &[SAMPLER, R3]] }),
    (&[Class::Cube], Entry { name: "GatherAlpha", answer: Answer::Four, overloads: &[&[SAMPLER, R3, STATUS], &[SAMPLER, R3]] }),
    (&[Class::Cube], Entry { name: "GatherCmp", answer: Answer::Four, overloads: &[&[COMPARISON, R3, R1, STATUS], &[COMPARISON, R3, R1]] }),
    (&[Class::Cube], Entry { name: "GatherCmpRed", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1],
        &[COMPARISON, R3, R1, STATUS],
    ] }),
    (&[Class::Cube], Entry { name: "GatherCmpGreen", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1, STATUS],
        &[COMPARISON, R3, R1],
    ] }),
    (&[Class::Cube], Entry { name: "GatherCmpBlue", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1, STATUS],
        &[COMPARISON, R3, R1],
    ] }),
    (&[Class::Cube], Entry { name: "GatherCmpAlpha", answer: Answer::Four, overloads: &[
        &[COMPARISON, R3, R1, STATUS],
        &[COMPARISON, R3, R1],
    ] }),
    (&[Class::CubeArray], Entry { name: "Sample", answer: Answer::Element, overloads: &[
        &[SAMPLER, R4],
        &[SAMPLER, R4, R1],
        &[SAMPLER, R4, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "SampleBias", answer: Answer::Element, overloads: &[
        &[SAMPLER, R4, R1],
        &[SAMPLER, R4, R1, R1],
        &[SAMPLER, R4, R1, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "SampleCmp", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R4, Slot::In(REAL, Form::One)],
        &[COMPARISON, R4, R1, R1],
        &[COMPARISON, R4, R1, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "SampleCmpLevelZero", answer: Answer::Fixed(Scalar::Float, Shape::One), overloads: &[
        &[COMPARISON, R4, Slot::In(REAL, Form::One)],
        &[COMPARISON, R4, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "SampleGrad", answer: Answer::Element, overloads: &[
        &[SAMPLER, R4, R3, R3],
        &[SAMPLER, R4, R3, R3, R1],
        &[SAMPLER, R4, R3, R3, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "SampleLevel", answer: Answer::Element, overloads: &[
        &[SAMPLER, R4, R1],
        &[SAMPLER, R4, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "Gather", answer: Answer::Four, overloads: &[&[SAMPLER, R4], &[SAMPLER, R4, STATUS]] }),
    (&[Class::CubeArray], Entry { name: "GatherRed", answer: Answer::Four, overloads: &[&[SAMPLER, R4], &[SAMPLER, R4, STATUS]] }),
    (&[Class::CubeArray], Entry { name: "GatherGreen", answer: Answer::Four, overloads: &[&[SAMPLER, R4], &[SAMPLER, R4, STATUS]] }),
    (&[Class::CubeArray], Entry { name: "GatherBlue", answer: Answer::Four, overloads: &[&[SAMPLER, R4, STATUS], &[SAMPLER, R4]] }),
    (&[Class::CubeArray], Entry { name: "GatherAlpha", answer: Answer::Four, overloads: &[&[SAMPLER, R4, STATUS], &[SAMPLER, R4]] }),
    (&[Class::CubeArray], Entry { name: "GatherCmp", answer: Answer::Four, overloads: &[
        &[COMPARISON, R4, R1, STATUS],
        &[COMPARISON, R4, R1],
    ] }),
    (&[Class::CubeArray], Entry { name: "GatherCmpRed", answer: Answer::Four, overloads: &[
        &[COMPARISON, R4, R1],
        &[COMPARISON, R4, R1, STATUS],
    ] }),
    (&[Class::CubeArray], Entry { name: "GatherCmpGreen", answer: Answer::Four, overloads: &[
        &[COMPARISON, R4, R1, STATUS],
        &[COMPARISON, R4, R1],
    ] }),
    (&[Class::CubeArray], Entry { name: "GatherCmpBlue", answer: Answer::Four, overloads: &[
        &[COMPARISON, R4, R1, STATUS],
        &[COMPARISON, R4, R1],
    ] }),
    (&[Class::CubeArray], Entry { name: "GatherCmpAlpha", answer: Answer::Four, overloads: &[
        &[COMPARISON, R4, R1, STATUS],
        &[COMPARISON, R4, R1],
    ] }),
];
