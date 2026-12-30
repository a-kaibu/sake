//! 書体の合い方の性質。

use super::{BOLD, Judged, OBLIQUE, Shape, apart, dot, preferred};

/// 任意の形。
fn any_shape() -> Shape {
    Shape { weight: kani::any(), stretch: kani::any(), style: kani::any() }
}

/// 書体の表にありうる形: 太さは 1 から 999、幅は 1 から 9、傾きは 0 から 2。
fn listed_shape() -> Shape {
    let shape = any_shape();
    kani::assume((1..1000).contains(&shape.weight) && (1..10).contains(&shape.stretch) && (0..3).contains(&shape.style));
    shape
}

/// 矢は重み付きの差を 32 ビットに折り返したもので、差は成分ごと、内積は基底との積が成分になり、小さい矢では数学の内積と同じ。
#[kani::proof]
#[kani::unwind(13)]
fn dwrite_match_arrows() {
    let shape = any_shape();
    let wrapped = |value: i64| i32::from_le_bytes(value.to_le_bytes()[..4].try_into().unwrap());
    let arrow = shape.arrow();
    assert_eq!(arrow, [wrapped((i64::from(shape.stretch) - 5) * 1100), wrapped(i64::from(shape.style) * 700), wrapped((i64::from(shape.weight) - 400) * 5)]);
    let other: [i32; 3] = kani::any();
    let between = apart(arrow, other);
    for at in 0..3 {
        assert_eq!(between[at], wrapped(i64::from(arrow[at]) - i64::from(other[at])));
        let mut base = [0; 3];
        base[at] = 1;
        assert_eq!((dot(other, base), dot(base, other)), (other[at], other[at]));
    }
    let (left, right): ([i8; 3], [i8; 3]) = (kani::any(), kani::any());
    kani::assume(left.iter().chain(&right).all(|part| (-8..8).contains(part)));
    let expected = (0..3).map(|at| i32::from(left[at]) * i32::from(right[at])).sum::<i32>();
    assert_eq!(dot(left.map(i32::from), right.map(i32::from)), expected);
}

/// 模倣は、太さ 550 以下の書体に 550 を超えて 100 より遠い太さを頼まれたときの太字と、立った書体に傾きを頼まれたときの斜体だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_match_simulations() {
    let (shape, wanted) = (listed_shape(), any_shape());
    let made = shape.drawn(wanted);
    let bold = wanted.weight > 550 && shape.weight <= 550 && i64::from(wanted.weight) - i64::from(shape.weight) > 100;
    let oblique = wanted.style != 0 && shape.style == 0;
    assert_eq!(made.simulations, if bold { BOLD } else { 0 } + if oblique { OBLIQUE } else { 0 });
    assert_eq!(made.shape, Shape { weight: if bold { 700 } else { shape.weight }, stretch: shape.stretch, style: if oblique { 1 } else { shape.style } });
    assert_eq!(shape.simulated(made.simulations), made.shape);
}

/// 任意の合い方の二つの書体は、互いに合うことも、自分より合うことも無く、形か模倣が違えば片方が合い、本物の太字は同じ幅と傾きの模倣の太字に勝つ。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_match_order() {
    let wanted = any_shape();
    let judged = || Judged { gap: kani::any(), toward: kani::any() };
    let a = (listed_shape().drawn(wanted), judged());
    let b = (listed_shape().drawn(wanted), judged());
    assert!(!preferred(a, a));
    assert!(!(preferred(a, b) && preferred(b, a)));
    let (left, right) = (a.0, b.0);
    if left != right {
        assert!(preferred(a, b) || preferred(b, a));
    }
    let alike = (left.shape.stretch, left.shape.style) == (right.shape.stretch, right.shape.style);
    if alike && left.simulations & BOLD == 0 && left.shape.weight > 550 && right.simulations & BOLD != 0 {
        assert!(preferred(a, b));
    }
}
