//! 二つの数の順 (oleaut32 の `VarCmp`)。
//!
//! 全て Windows 実機 (guest/varcmp.golden・guest/varcmpkind.golden・guest/varcmpedge.golden) で測った。
//! - VT_DECIMAL が在れば DECIMAL どうし、無くて VT_CY が在れば通貨どうし、無くて浮動小数点の数が在れば浮動小数点の数どうし、他は整数どうしで比べる。
//! - DECIMAL へは、単精度の数も倍精度に広げて 15 桁に丸める。入らない数は符号だけを見て、NaN は (符号が在っても) 大きい。
//! - 通貨へは一番近い値に丸め、入らない浮動小数点の数は符号だけを見る。NaN はどの通貨とも等しい。入らない VT_I8 だけは DISP_E_OVERFLOW。
//! - 単精度と倍精度か日時は単精度に丸めて、単精度と整数は倍精度で比べる。NaN はどの数とも等しい。
//! - VT_UI1 と真偽の値は、真偽の値の下の 8 ビットを符号の無い数として比べる。他の整数とは、真偽の値は符号の付いた 16 ビットの数。

use core::cmp::Ordering;

use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, Mode, Size};

use sake_num::{OrAbsent as _, Absent};
use crate::Refused;
use crate::amount::{Amount, Whole};
use crate::decimal::{Decimal, Precise};

use super::compute::Operand;
use super::grade::Grade;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// VarCmp の、順 `order` の答え (小さいなら 0、等しいなら 1、大きいなら 2)。
#[must_use]
pub const fn code(order: Ordering) -> u32 {
    match order {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    }
}

/// 左右を入れ替えて比べた答え `answer` を、元の左右の答えにする。失敗の HRESULT も順の番号も 2 から引く (Windows の通り)。
#[must_use]
pub const fn reversed(answer: u32) -> u32 {
    2_u32.wrapping_sub(answer)
}

/// 数 `left` と `right` の順。
///
/// # 契約
/// - 拒む: 通貨との組で、通貨に入らない VT_I8 は DISP_E_OVERFLOW
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmp::the_default_host_matches_windows) @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows)
pub fn ordered(left: &Operand, right: &Operand) -> Result<Ordering, Refused> {
    let either = |grade: Grade| left.grade == grade || right.grade == grade;
    let (first, second) = (&left.amount, &right.amount);
    if either(Grade::Decimal) {
        return Ok(placed(exact(first)?, exact(second)?, Decimal::order));
    }
    if either(Grade::Money) {
        return Ok(placed(money(first)?, money(second)?, i64::cmp));
    }
    let real = either(Grade::Double) || either(Grade::Date);
    if real || either(Grade::Single) {
        let (first, second) = (first.double()?, second.double()?);
        let order = if real && either(Grade::Single) { single(first).partial_cmp(&single(second)) } else { first.partial_cmp(&second) };
        return Ok(order.absent(Absent::Windows("varcmpedge"), Ordering::Equal));
    }
    Ok(whole(first, second))
}

/// 比べる種類にした数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placed<T> {
    /// 種類の範囲より小さい。
    Below,
    /// 範囲の中の値。
    Within(T),
    /// 種類の範囲より大きい。
    Above,
    /// どの値とも等しい。
    Any,
}

/// 比べる種類にした二つの数の順。範囲の中の値どうしは `order` の順。
///
/// # 契約
/// - 後: 範囲の外の数は、もう一方が何でも範囲のその側に在る @kani(oleaut_order_places)
fn placed<T>(left: Placed<T>, right: Placed<T>, order: impl FnOnce(&T, &T) -> Ordering) -> Ordering {
    match (left, right) {
        (Placed::Any, _) | (_, Placed::Any) => Ordering::Equal,
        (Placed::Within(left), Placed::Within(right)) => order(&left, &right),
        (Placed::Above, _) | (_, Placed::Below) => Ordering::Greater,
        (Placed::Below, _) | (_, Placed::Above) => Ordering::Less,
    }
}

/// DECIMAL にした数。
///
/// # 契約
/// - 拒む: 読めない文字列の数は [`Amount::decimal`] の拒むもの
/// - 後: 入らない浮動小数点の数は、負なら `Below`、他 (NaN も) は `Above` @test(sake::guests varcmpedge::the_default_host_matches_windows)
fn exact(amount: &Amount) -> Result<Placed<Decimal>, Refused> {
    let Amount::Real(value, _) = amount else { return amount.decimal().map(Placed::Within) };
    let outside = if *value < 0.0 { Placed::Below } else { Placed::Above };
    Ok(Decimal::from_real(*value, Precise::Fifteen).map(Placed::Within).absent(Absent::Windows("varcmpedge"), outside))
}

/// 通貨にした数。
///
/// # 契約
/// - 拒む: 入らない整数は DISP_E_OVERFLOW
/// - 後: 入らない浮動小数点の数は符号の側、NaN は `Any` @test(sake::guests varcmpedge::the_default_host_matches_windows)
fn money(amount: &Amount) -> Result<Placed<i64>, Refused> {
    match (amount, amount.money()) {
        (_, Ok(value)) => Ok(Placed::Within(value)),
        (Amount::Real(value, _), Err(_)) if value.is_nan() => Ok(Placed::Any),
        (Amount::Real(value, _), Err(_)) => Ok(if *value < 0.0 { Placed::Below } else { Placed::Above }),
        (_, Err(refused)) => Err(refused),
    }
}

/// 単精度に丸めた数。入らない数は無限になる。
///
/// # 契約
/// - 後: 一番近い単精度の数 (真ん中なら偶数) @test(sake::guests varcmpedge::the_default_host_matches_windows)
fn single(value: f64) -> f32 {
    f32::from_bits(low32(ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits))
}

/// 整数 `left` と `right` の順。
///
/// # 契約
/// - 後: 規則はこのファイルの先頭。左右を入れ替えれば逆の順 @kani(oleaut_order_whole) @test(sake::guests varcmpedge::the_default_host_matches_windows)
fn whole(left: &Amount, right: &Amount) -> Ordering {
    let bytes = matches!(left, Amount::Whole(Whole::Byte, _)) || matches!(right, Amount::Whole(Whole::Byte, _));
    let value = |amount: &Amount| match amount {
        Amount::Truth(value) if bytes => {
            let [low, _] = value.to_le_bytes();
            i128::from(low)
        }
        Amount::Truth(value) => i128::from(*value),
        Amount::Whole(_, value) => *value,
        Amount::Real(..) | Amount::Money(_) | Amount::Decimal(_) | Amount::Text(_) => 0,
    };
    value(left).cmp(&value(right))
}
