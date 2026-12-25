use proptest::array::uniform3;
use proptest::prelude::*;

use sake_cpu::ieee::Mode;
use sake_float::{Floats, Single};

use super::{Build, Opening, dot};
use crate::x3daudio::scene::Vector;

/// Windows の初めの計算の環境。
fn floats() -> Floats {
    Floats::new(Mode::NEAREST, 0x027F)
}

/// 値 `value` の単精度。
fn single(value: f32) -> Single {
    floats().single(value.to_bits())
}

/// 単精度の値。
fn value(single: Single) -> f32 {
    f32::from_bits(single.bits())
}

/// 欄が ±1000 の中のベクトル。
fn vectors() -> impl Strategy<Value = Vector> {
    uniform3(-1000.0f32..1000.0).prop_map(|words| words.map(single))
}

/// 二つの DLL の作り。
fn builds() -> impl Strategy<Value = Build> {
    prop_oneof![Just(Build::X87), Just(Build::Sse2)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 内積は並びの順に依らず、長さは 0 以上で、二乗は自分との内積に近い。
    #[test]
    fn lengths_agree_with_the_inner_product(build in builds(), one in vectors(), other in vectors()) {
        prop_assert_eq!(value(dot(one, other)).to_bits(), value(dot(other, one)).to_bits());
        let length = value(build.length(one));
        let squared = f64::from(value(dot(one, one)));
        prop_assert!(length >= 0.0);
        prop_assert!((f64::from(length) * f64::from(length) - squared).abs() <= squared * 1e-6);
    }

    /// 向きの成分を長さで割った値は、長さ 1 の軸に対して -1 から 1 の間。
    #[test]
    fn shares_along_a_unit_axis_are_cosines(build in builds(), toward in vectors(), axis in 0..3usize) {
        let length = build.length(toward);
        prop_assume!(value(length) > 0.001);
        let mut unit = [single(0.0); 3];
        unit[axis] = single(1.0);
        prop_assert!(value(build.share(toward, unit, length)).abs() <= 1.000_001);
    }

    /// 円錐の中の位置は、内側の角が広がると外へ出ない。
    #[test]
    fn a_wider_inner_cone_keeps_what_was_inside(build in builds(), toward in vectors(), narrow in 0.0f32..3.0, more in 0.0f32..3.0) {
        let length = build.length(toward);
        prop_assume!(value(length) > 0.001);
        let axis = [single(0.0), single(0.0), single(1.0)];
        let wide = (narrow + more).min(6.0);
        let inside = |inner: f32| {
            build.opening((toward, length), axis, (single(inner), single(6.2))).map(|(opening, _)| matches!(opening, Opening::Inner)).map_err(|_| TestCaseError::fail("角が大きすぎる"))
        };
        prop_assert!(!inside(narrow)? || inside(wide)?);
    }
}
