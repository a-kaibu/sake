//! テクスチャの値の Kani の証明: ゲストの渡すどの語と数でも、受け付けるものと残る値が決めた通りで、誤りなら変わらない。

use super::blend::Env;
use super::coords::{GenChange, Gens};
use crate::command::Given;
use crate::error::GlError;
use crate::value::Value;

/// 0 へ寄せた `value` が `words` のどれか。
fn among(value: f32, words: &[u32]) -> bool {
    words.iter().any(|word| (*word as f32) <= value && value < (*word + 1) as f32)
}

/// 合わせ方は四つの語だけ。色は四つの数で渡したときだけで、0 から 1 に収まる。
#[kani::proof]
#[kani::unwind(6)]
fn gl_texture_environment() {
    let (target, name, value): (u32, u32, f32) = kani::any();
    let mut env = Env::START;
    let is_mode = target == 0x2300 && name == 0x2200 && among(value, &[0xbe2, 0x1e01, 0x2100, 0x2101]);
    assert!(env.set(target, name, Given::One(value)) == if is_mode { Ok(()) } else { Err(GlError::InvalidEnum) });
    if is_mode {
        assert!(env.get(target, name) == Ok(vec![Value::Int(value as i32)]));
    } else {
        assert!(env == Env::START);
    }
    kani::assume(!value.is_nan());
    assert!(env.set(0x2300, 0x2201, Given::Many([value; 4])) == Ok(()));
    let read = env.get(0x2300, 0x2201);
    assert!(matches!(read.as_deref(), Ok([Value::Color(red), _, _, _]) if (0.0..=1.0).contains(red)));
}

/// 作り方は三つの語だけで、奥と割る数は球の写像を受けない。物の座標の面は四つの数のまま残る。
#[kani::proof]
#[kani::unwind(6)]
fn gl_texture_generation() {
    let (axis, name, value): (u32, u32, f32) = kani::any();
    let mut gens = Gens::START;
    let sphere = among(value, &[0x2402]) && axis < 0x2002;
    let is_mode = 0x2000 <= axis && axis < 0x2004 && name == 0x2500 && (among(value, &[0x2400, 0x2401]) || sphere);
    let change = GenChange::new(axis, name, Given::One(value));
    assert!(change.is_ok() == is_mode && (is_mode || change == Err(GlError::InvalidEnum)));
    if let Ok(change) = change {
        gens.set(change);
        assert!(gens.get(axis, name) == Ok(vec![Value::Int(value as i32)]));
    }
    let axis = axis & 3 | 0x2000;
    kani::assume(!value.is_nan());
    let Ok(change) = GenChange::new(axis, 0x2501, Given::Many([value; 4])) else { panic!("四つの数の面は受ける") };
    gens.set(change);
    assert!(gens.get(axis, 0x2501) == Ok(vec![Value::Float(value); 4]));
}
