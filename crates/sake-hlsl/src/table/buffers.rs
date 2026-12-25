//! 読み書きと大きさのメソッド。

use crate::kinds::{Class, Scalar, Shape};
use crate::overload::{Answer, Entry, Form, INT, REAL, Slot, UINT, WHOLE, WORD};

/// 読めたかどうかの答え。
const STATUS: Slot = Slot::Out(UINT, Form::One, "status");
/// 1つの uint。
const U: Slot = Slot::In(UINT, Form::One);
/// 1 個の int の並び。
const I1: Slot = Slot::In(INT, Form::Exact(1));
/// 2 個の int の並び。
const I2: Slot = Slot::In(INT, Form::Exact(2));
/// 3 個の int の並び。
const I3: Slot = Slot::In(INT, Form::Exact(3));
/// 4 個の int の並び。
const I4: Slot = Slot::In(INT, Form::Exact(4));

/// 読み書きと大きさのメソッド。
pub(crate) static BUFFERS: [(&[Class], Entry); 48] = [
    (&[Class::Buffer, Class::RwTexture1, Class::RovTexture1], Entry { name: "Load", answer: Answer::Element, overloads: &[
        &[I1],
        &[I1, STATUS],
    ] }),
    (&[Class::Buffer, Class::Bytes, Class::RwBytes, Class::RwBuffer, Class::RovBuffer, Class::RovBytes], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width")],
    ] }),
    (&[Class::Bytes, Class::RwBytes, Class::RovBytes], Entry { name: "Load", answer: Answer::Fixed(Scalar::Uint, Shape::One), overloads: &[
        &[U],
        &[U, STATUS],
    ] }),
    (&[Class::Bytes, Class::RwBytes, Class::RovBytes], Entry { name: "Load2", answer: Answer::Fixed(Scalar::Uint, Shape::Vector(2)), overloads: &[
        &[U],
        &[U, STATUS],
    ] }),
    (&[Class::Bytes, Class::RwBytes, Class::RovBytes], Entry { name: "Load3", answer: Answer::Fixed(Scalar::Uint, Shape::Vector(3)), overloads: &[
        &[U],
        &[U, STATUS],
    ] }),
    (&[Class::Bytes, Class::RwBytes, Class::RovBytes], Entry { name: "Load4", answer: Answer::Fixed(Scalar::Uint, Shape::Vector(4)), overloads: &[
        &[U],
        &[U, STATUS],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "Store", answer: Answer::Void, overloads: &[&[U, U]] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "Store2", answer: Answer::Void, overloads: &[
        &[U, Slot::In(UINT, Form::Exact(2))],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "Store3", answer: Answer::Void, overloads: &[
        &[U, Slot::In(UINT, Form::Exact(3))],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "Store4", answer: Answer::Void, overloads: &[
        &[U, Slot::In(UINT, Form::Exact(4))],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedAdd", answer: Answer::Void, overloads: &[
        &[U, U],
        &[U, U, Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedAnd", answer: Answer::Void, overloads: &[
        &[U, U],
        &[U, U, Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedCompareExchange", answer: Answer::Void, overloads: &[
        &[U, U, U, Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedCompareStore", answer: Answer::Void, overloads: &[&[U, U, U]] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedExchange", answer: Answer::Void, overloads: &[
        &[U, Slot::In(WORD, Form::One), Slot::Out(WORD, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedMax", answer: Answer::Void, overloads: &[
        &[U, Slot::In(WHOLE, Form::One)],
        &[U, Slot::In(WHOLE, Form::One), Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedMin", answer: Answer::Void, overloads: &[
        &[U, Slot::In(WHOLE, Form::One)],
        &[U, Slot::In(WHOLE, Form::One), Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedOr", answer: Answer::Void, overloads: &[
        &[U, U],
        &[U, U, Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::RwBytes, Class::RovBytes], Entry { name: "InterlockedXor", answer: Answer::Void, overloads: &[
        &[U, U],
        &[U, U, Slot::Out(UINT, Form::One, "original")],
    ] }),
    (&[Class::Structured, Class::RwStructured, Class::RwBuffer, Class::RovBuffer, Class::RovStructured], Entry { name: "Load", answer: Answer::Element, overloads: &[
        &[Slot::In(INT, Form::One)],
        &[Slot::In(INT, Form::One), STATUS],
    ] }),
    (&[Class::Structured, Class::RwStructured, Class::Append, Class::Consume, Class::RovStructured], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "count"), Slot::Out(UINT, Form::One, "stride")],
    ] }),
    (&[Class::RwStructured, Class::RovStructured], Entry { name: "IncrementCounter", answer: Answer::Fixed(Scalar::Uint, Shape::One), overloads: &[
        &[],
    ] }),
    (&[Class::RwStructured, Class::RovStructured], Entry { name: "DecrementCounter", answer: Answer::Fixed(Scalar::Uint, Shape::One), overloads: &[
        &[],
    ] }),
    (&[Class::Append, Class::Points, Class::Lines, Class::Triangles], Entry { name: "Append", answer: Answer::Void, overloads: &[
        &[Slot::Element],
    ] }),
    (&[Class::Consume], Entry { name: "Consume", answer: Answer::Element, overloads: &[&[]] }),
    (&[Class::Texture1], Entry { name: "Load", answer: Answer::Element, overloads: &[&[I2], &[I2, I1], &[I2, I1, STATUS]] }),
    (&[Class::Texture1], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[U, Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "levels")],
        &[U, Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "levels")],
        &[Slot::Out(UINT, Form::One, "width")],
        &[Slot::Out(REAL, Form::One, "width")],
    ] }),
    (&[Class::Texture1Array], Entry { name: "Load", answer: Answer::Element, overloads: &[&[I3], &[I3, I1], &[I3, I1, STATUS]] }),
    (&[Class::Texture1Array], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[U, Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "elements"), Slot::Out(UINT, Form::One, "levels")],
        &[U, Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "elements"), Slot::Out(REAL, Form::One, "levels")],
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "elements")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "elements")],
    ] }),
    (&[Class::Texture2], Entry { name: "Load", answer: Answer::Element, overloads: &[&[I3], &[I3, I2], &[I3, I2, STATUS]] }),
    (&[Class::Texture2, Class::Cube], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[U, Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "levels")],
        &[U, Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "levels")],
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height")],
    ] }),
    (&[Class::Texture2Array], Entry { name: "Load", answer: Answer::Element, overloads: &[&[I4], &[I4, I2], &[I4, I2, STATUS]] }),
    (&[Class::Texture2Array, Class::CubeArray], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[U, Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "elements"), Slot::Out(UINT, Form::One, "levels")],
        &[U, Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "elements"), Slot::Out(REAL, Form::One, "levels")],
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "elements")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "elements")],
    ] }),
    (&[Class::Texture2Ms], Entry { name: "Load", answer: Answer::Element, overloads: &[&[I2, I1], &[I2, I1, I2], &[I2, I1, I2, STATUS]] }),
    (&[Class::Texture2Ms], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "samples")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "samples")],
    ] }),
    (&[Class::Texture2Ms, Class::Texture2MsArray], Entry { name: "GetSamplePosition", answer: Answer::Fixed(Scalar::Float, Shape::Vector(2)), overloads: &[
        &[I1],
    ] }),
    (&[Class::Texture2MsArray], Entry { name: "Load", answer: Answer::Element, overloads: &[
        &[I3, I1],
        &[I3, I1, I2],
        &[I3, I1, I2, STATUS],
    ] }),
    (&[Class::Texture2MsArray], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "elements"), Slot::Out(UINT, Form::One, "samples")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "elements"), Slot::Out(REAL, Form::One, "samples")],
    ] }),
    (&[Class::Texture3], Entry { name: "Load", answer: Answer::Element, overloads: &[&[I4], &[I4, I3], &[I4, I3, STATUS]] }),
    (&[Class::Texture3], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[U, Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "depth"), Slot::Out(UINT, Form::One, "levels")],
        &[U, Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "depth"), Slot::Out(REAL, Form::One, "levels")],
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "depth")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "depth")],
    ] }),
    (&[Class::RwTexture1, Class::RovTexture1], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width")],
        &[Slot::Out(REAL, Form::One, "width")],
    ] }),
    (&[Class::RwTexture1Array, Class::RwTexture2, Class::RovTexture2, Class::RovTexture1Array], Entry { name: "Load", answer: Answer::Element, overloads: &[
        &[I2],
        &[I2, STATUS],
    ] }),
    (&[Class::RwTexture1Array, Class::RovTexture1Array], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "elements")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "elements")],
    ] }),
    (&[Class::RwTexture2, Class::RovTexture2], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height")],
    ] }),
    (&[Class::RwTexture2Array, Class::RwTexture3, Class::RovTexture2Array, Class::RovTexture3], Entry { name: "Load", answer: Answer::Element, overloads: &[
        &[I3],
        &[I3, STATUS],
    ] }),
    (&[Class::RwTexture2Array, Class::RovTexture2Array], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "elements")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "elements")],
    ] }),
    (&[Class::RwTexture3, Class::RovTexture3], Entry { name: "GetDimensions", answer: Answer::Void, overloads: &[
        &[Slot::Out(UINT, Form::One, "width"), Slot::Out(UINT, Form::One, "height"), Slot::Out(UINT, Form::One, "depth")],
        &[Slot::Out(REAL, Form::One, "width"), Slot::Out(REAL, Form::One, "height"), Slot::Out(REAL, Form::One, "depth")],
    ] }),
    (&[Class::Points, Class::Lines, Class::Triangles], Entry { name: "RestartStrip", answer: Answer::Void, overloads: &[&[]] }),
];
