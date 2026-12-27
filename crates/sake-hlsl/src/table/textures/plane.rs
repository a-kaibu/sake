//! 2 次元のテクスチャの標本を取るメソッド。
use crate::kinds::{Class, Scalar, Shape};
use crate::overload::{Answer, Entry};
use super::{SAMPLER, COMPARISON, STATUS, R1, R2, R3, I2};

/// 2 次元のテクスチャの、標本を取るメソッド。
pub(crate) static PLANE: [(&[Class], Entry); 34] = [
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
];
