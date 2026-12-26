use proptest::array::uniform3;
use proptest::prelude::*;

use sake_cpu::ieee::Mode;
use sake_float::{Floats, Single};

use super::{Build, Function, Opening, dot};
use crate::x3daudio::scene::{Vector, cross, minus};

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

    /// 外積は、丸めの起きない整数では、二つの辺に直交し、順を替えると向きが逆になり、同じ点からの差の外積は面積の二倍になる。
    #[test]
    fn a_cross_product_stands_on_both_edges(points in uniform3(uniform3(-64i16..=64))) {
        let [a, b, c] = points.map(|point| point.map(|word| single(f32::from(word))));
        let (one, other) = (minus(b, a), minus(c, a));
        let normal = cross(one, other);
        prop_assert_eq!((value(dot(normal, one)), value(dot(normal, other))), (0.0, 0.0));
        prop_assert_eq!(cross(other, one).map(|word| -value(word)), normal.map(value));
        prop_assert_eq!(minus(a, b).map(|word| -value(word)), one.map(value));
        // 最初の点が原点なら、三つ目の欄は平面の上の行列式。
        let [[ax, ay, _], [bx, by, _], [cx, cy, _]] = points.map(|point| point.map(f32::from));
        prop_assert_eq!(value(normal[2]), (bx - ax) * (cy - ay) - (by - ay) * (cx - ax));
    }

    /// 二つの向きの間の傾きは、反対側から測った傾きの逆数で、割り切れる所では三角比の表の値になる。
    #[test]
    fn slopes_from_both_sides_are_reciprocal(build in builds(), left in 0.01f32..3.0, right in 0.01f32..3.0) {
        let slope = |left, right| build.slope(single(left), single(right)).map(value).map_err(|_| TestCaseError::fail("角が大きすぎる"));
        let (one, other) = (slope(left, right)?, slope(right, left)?);
        prop_assert!((f64::from(one) * f64::from(other) - 1.0).abs() < 1e-3, "{one} {other}");
        prop_assert!((one > 1.0) == (left > right) || (one - 1.0).abs() < 1e-5);
        // 角の比が 1 対 2 なら、30 度の正接。
        prop_assert!((slope(left, left * 2.0)? - 0.577_350_26).abs() < 1e-6);
    }

    /// 三角関数は、正弦が奇関数で余弦が偶関数、二乗の和が 1、正接がその比で、倍角の式を満たす。範囲の外の角は三つとも拒む。
    #[test]
    fn trigonometry_keeps_its_identities(build in builds(), angle in -3.0f32..3.0) {
        let of = |angle: f32, function: Function| build.trig(single(angle), function).map(|word| f64::from(value(word))).map_err(|_| TestCaseError::fail("角が大きすぎる"));
        let (sin, cos) = (of(angle, Function::Sin)?, of(angle, Function::Cos)?);
        prop_assert_eq!((of(-angle, Function::Sin)?, of(-angle, Function::Cos)?), (-sin, cos));
        prop_assert!((sin * sin + cos * cos - 1.0).abs() < 1e-6);
        prop_assert!((of(angle * 2.0, Function::Sin)? - 2.0 * sin * cos).abs() < 1e-6);
        prop_assert!((of(angle, Function::Tan)? * cos - sin).abs() < 1e-6);
        // 小さい角の正弦は、角そのものに近い。
        prop_assert!((of(angle / 1024.0, Function::Sin)? * 1024.0 - f64::from(angle)).abs() < 1e-4);
        let huge = [Function::Sin, Function::Cos, Function::Tan].map(|function| build.trig(single(1e30), function).is_err());
        prop_assert_eq!(huge, [huge[0]; 3]);
    }
}
