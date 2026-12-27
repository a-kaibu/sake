//! 3 次元と立方体のテクスチャの標本を取るメソッド。
use crate::kinds::{Class, Scalar, Shape};
use crate::overload::{Answer, Entry, Form, REAL, Slot};
use super::{SAMPLER, COMPARISON, STATUS, R1, R3, R4, I3};

/// 3 次元と立方体のテクスチャの、標本を取るメソッド。
pub(crate) static SOLID: [(&[Class], Entry); 38] = [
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
