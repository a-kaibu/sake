//! テクスチャの値の Kani の証明: ゲストの渡すどの語と数でも、受け付けるものと残る値が決めた通りで、誤りなら変わらない。

use crate::query::Ask;
use super::blend::Env;
use super::coords::{GenChange, Gens};
use super::library::run;
use super::object::Params;
use crate::command::Given;
use crate::error::GlError;
use crate::value::Value;

/// 0 へ寄せた `value` が `words` のどれか。
fn among(value: f32, words: &[u32]) -> bool {
    words.iter().any(|word| (*word as f32) <= value && value < (*word + 1) as f32)
}

/// 合わせ方は五つの語だけ。色は四つの数で渡したときだけで、0 から 1 に収まる。
#[kani::proof]
#[kani::unwind(6)]
fn gl_texture_environment() {
    let (target, name, value): (u32, u32, f32) = kani::any();
    let mut env = Env::START;
    let is_mode = target == 0x2300 && name == 0x2200 && among(value, &[0x104, 0xbe2, 0x1e01, 0x2100, 0x2101]);
    assert!(env.set(Ask { of: target, name }, Given::One(value)) == if is_mode { Ok(()) } else { Err(GlError::InvalidEnum) });
    if is_mode {
        assert!(env.get(Ask { of: target, name }) == Ok(vec![Value::Int(value as i32)]));
    } else {
        assert!(env == Env::START);
    }
    kani::assume(!value.is_nan());
    assert!(env.set(Ask { of: 0x2300, name: 0x2201 }, Given::Many([value; 4])) == Ok(()));
    let read = env.get(Ask { of: 0x2300, name: 0x2201 });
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
    let change = GenChange::new(Ask { of: axis, name }, Given::One(value));
    assert!(change.is_ok() == is_mode && (is_mode || change == Err(GlError::InvalidEnum)));
    if let Ok(change) = change {
        gens.set(change);
        assert!(gens.get(Ask { of: axis, name }) == Ok(vec![Value::Int(value as i32)]));
    }
    let axis = axis & 3 | 0x2000;
    kani::assume(!value.is_nan());
    let Ok(change) = GenChange::new(Ask { of: axis, name: 0x2501 }, Given::Many([value; 4])) else { panic!("四つの数の面は受ける") };
    gens.set(change);
    assert!(gens.get(Ask { of: axis, name: 0x2501 }) == Ok(vec![Value::Float(value); 4]));
}

/// 空きの並びはどれも使われておらず、より小さい所には無い。
#[kani::proof]
#[kani::unwind(4)]
fn gl_texture_run() {
    let used: [u32; 3] = kani::any();
    let (count, before): (u32, u32) = kani::any();
    kani::assume(0 < used[0] && used[0] < used[1] && used[1] < used[2] && used[2] < 0x8000_0000);
    kani::assume(0 < count && count < 0x4000_0000);
    let first = run(used.into_iter(), count);
    let hit = |from: u32| used.iter().any(|name| from <= *name && *name < from + count);
    assert!(first != 0 && !hit(first));
    kani::assume(0 < before && before < first);
    assert!(hit(before));
}

/// 見つけ方は決まった語だけ。縁の色と優先度は 0 から 1 に収まる。
#[kani::proof]
#[kani::unwind(8)]
fn gl_texture_parameters() {
    let (name, value): (u32, f32) = kani::any();
    kani::assume(!value.is_nan());
    let mut params = Params::START;
    let known = match name {
        0x2800 => among(value, &[0x2600, 0x2601]),
        0x2801 => among(value, &[0x2600, 0x2601, 0x2700, 0x2701, 0x2702, 0x2703]),
        0x2802 | 0x2803 => among(value, &[0x2900, 0x2901]),
        _ => name == 0x8066,
    };
    assert!(params.set(name, Given::One(value)) == if known { Ok(()) } else { Err(GlError::InvalidEnum) });
    if known && name != 0x8066 {
        assert!(params.get(name) == Ok(vec![Value::Int(value as i32)]));
    } else if !known {
        assert!(params == Params::START);
    }
    assert!((0.0..=1.0).contains(&params.priority));
    assert!(params.set(0x1004, Given::Many([value; 4])) == Ok(()));
    assert!(params.border.iter().all(|part| (0.0..=1.0).contains(part)));
}
