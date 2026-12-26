//! 読む呼び出しの Kani の証明: 知っている語だけに答え、書いた値が決めた個数で返る。

use crate::query::Ask;
use crate::shared::Shared;
use super::{GlString, Look};
use crate::command::layout::Shape;
use crate::command::{Command, Given};
use crate::context::Context;
use crate::context::proofs::fresh;
use crate::error::GlError;
use crate::value::Value;

/// 光と材質と切り取る面の値は、名前の並びの長さだけ返る。
#[kani::proof]
#[kani::unwind(33)]
fn gl_query_lengths() {
    let (which, name): (u32, u32) = kani::any();
    let length = |shape: Shape| match shape {
        Shape::Unknown => None,
        Shape::One | Shape::Part => Some(1),
        Shape::Three => Some(3),
        Shape::Four | Shape::Color => Some(4),
    };
    let context = fresh();
    let answer = context.light(Ask { of: which, name });
    let expected = if 0x4000 <= which && which <= 0x4007 { length(Shape::of_light(name)) } else { None };
    assert!(answer.as_ref().ok().map(Vec::len) == expected && (answer.is_ok() || answer == Err(GlError::InvalidEnum)));
    let answer = context.material(Ask { of: which, name });
    // GL_AMBIENT_AND_DIFFUSE は書く名前で、読めない。
    let expected = if matches!(which, 0x404 | 0x405) && name != 0x1602 { length(Shape::of_material(name)) } else { None };
    assert!(answer.as_ref().ok().map(Vec::len) == expected && (answer.is_ok() || answer == Err(GlError::InvalidEnum)));
    let answer = context.plane(which);
    assert!(answer.as_ref().ok().map(Vec::len) == if 0x3000 <= which && which <= 0x3005 { Some(4) } else { None });
    assert!(Context::text(name).map(GlString::word) == if 0x1f00 <= name && name <= 0x1f03 { Ok(name) } else { Err(GlError::InvalidEnum) });
}

/// 書いた値が、そのままのビットで読める。
#[kani::proof]
#[kani::unwind(33)]
fn gl_query_values() {
    let (value, word): (f32, i32) = kani::any();
    let mut context = fresh();
    assert!(context.apply(&mut Shared::default(), &Command::Light(0x4000, 0x1207, Given::One(value))).is_err() == (value < 0.0));
    assert!(context.apply(&mut Shared::default(), &Command::Index(value)) == Ok(()));
    assert!(context.apply(&mut Shared::default(), &Command::Viewport([word, 2, 3, 4])) == Ok(()));
    let single = |values: Result<Vec<Value>, GlError>| match values.as_deref() {
        Ok([Value::Float(held)]) => Some(held.to_bits()),
        Ok(_) | Err(_) => None,
    };
    assert!(single(context.light(Ask { of: 0x4000, name: 0x1207 })) == Some(if value < 0.0 { 1.0 } else { value }.to_bits()));
    assert!(single(context.get(0xb01, Look { height: 4, bits: [8; 3] })) == Some(value.to_bits()));
    assert!(matches!(context.get(0xba2, Look { height: 4, bits: [8; 3] }).as_deref(), Ok([Value::Int(x), Value::Int(2), Value::Int(3), Value::Int(4)]) if *x == word));
    assert!(context.get(0xb0a, Look { height: 4, bits: [8; 3] }) == Err(GlError::InvalidEnum));
}
