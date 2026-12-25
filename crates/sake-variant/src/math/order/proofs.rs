//! 数の順の性質。Windows 実機との照合は guest/varcmp.c・guest/varcmpedge.c の縦断試験。

use core::cmp::Ordering;

use super::{Amount, Placed, Whole, placed, whole};

/// 任意の整数か真偽の値。
fn any_whole() -> Amount {
    match kani::any::<u8>() {
        0 => Amount::Truth(kani::any()),
        1 => Amount::Whole(Whole::Byte, i128::from(kani::any::<u8>())),
        2 => Amount::Whole(Whole::Short, i128::from(kani::any::<i16>())),
        3 => Amount::Whole(Whole::Long, i128::from(kani::any::<i32>())),
        _ => Amount::Whole(Whole::Huge, i128::from(kani::any::<i64>())),
    }
}

/// 整数の順は、左右を入れ替えれば逆になり、自分とは等しい。真偽の値が無ければ値の順。
#[kani::proof]
fn oleaut_order_whole() {
    let (left, right) = (any_whole(), any_whole());
    assert_eq!(whole(&left, &right), whole(&right, &left).reverse());
    assert_eq!(whole(&left, &left), Ordering::Equal);
    if let (Amount::Whole(_, first), Amount::Whole(_, second)) = (&left, &right) {
        assert_eq!(whole(&left, &right), first.cmp(second));
    }
}

/// 任意の、比べる種類にした数。
fn any_placed() -> Placed<i64> {
    match kani::any::<u8>() {
        0 => Placed::Below,
        1 => Placed::Above,
        2 => Placed::Any,
        _ => Placed::Within(kani::any()),
    }
}

/// 範囲の下の数は範囲の中の数より小さく、上の数は大きく、`Any` はどれとも等しい。範囲の中は渡した順。
#[kani::proof]
fn oleaut_order_places() {
    let (left, right) = (any_placed(), any_placed());
    let order = placed(left, right, i64::cmp);
    match (left, right) {
        (Placed::Any, _) | (_, Placed::Any) => assert_eq!(order, Ordering::Equal),
        (Placed::Within(first), Placed::Within(second)) => assert_eq!(order, first.cmp(&second)),
        (Placed::Below, Placed::Within(_) | Placed::Above) | (Placed::Within(_), Placed::Above) => assert_eq!(order, Ordering::Less),
        (Placed::Above, Placed::Within(_) | Placed::Below) | (Placed::Within(_), Placed::Below) => assert_eq!(order, Ordering::Greater),
        (Placed::Above, Placed::Above) | (Placed::Below, Placed::Below) => {}
    }
}
