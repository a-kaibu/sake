//! 浮動小数の比較と、大きい方・小さい方。

use sake_isa::{Operands, QuietNan};
use core::cmp::Ordering;

use super::{Env, Kind, Operand, Precision, Status, nans, unpack};

/// 二つの値を比べる。
///
/// # 契約
/// - 拒む: どちらかが NaN なら `None`。信号を出す NaN か、`quiet` が例外を起こす扱いなら IOC が積もる
/// - 後: 大小 (0 の符号は区別しない) @test(comparisons_match_the_host)
#[flux_rs::spec(fn(Precision, Operands<u64>, QuietNan, &mut Env) -> Option<Ordering>)]
pub fn compare(precision: Precision, Operands { a, b }: Operands<u64>, quiet: QuietNan, env: &mut Env) -> Option<Ordering> {
    let (x, y) = (unpack(precision, a, env), unpack(precision, b, env));
    if x.is_nan() || y.is_nan() {
        if quiet.raises() || x.kind == Kind::Signaling || y.kind == Kind::Signaling {
            env.status.raise(Status::INVALID);
        }
        return None;
    }
    Some(order(precision, x).cmp(&order(precision, y)))
}

/// NaN でない値の、大小の順の番号。
///
/// # 契約
/// - 後: 値が大きいほど大きく、どちらの 0 も 0 の番号 @test(comparisons_match_the_host)
const fn order(precision: Precision, x: Operand) -> i64 {
    if x.is_zero() {
        return 0;
    }
    let magnitude = (x.bits & !precision.sign()).cast_signed();
    if x.value.negative { magnitude.wrapping_neg() } else { magnitude }
}

/// 大小の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extreme {
    /// 大きい方を選ぶ (でなければ小さい方)。
    pub largest: bool,
    /// 片方だけが静かな NaN なら、数の方を選ぶ (FMAXNM など)。
    pub number: bool,
}

/// 大きい方か小さい方。
///
/// # 契約
/// - 後: 選んだ値。+0 は −0 より大きい @test(special_values_follow_the_rules_of_arm)
#[flux_rs::spec(fn(Precision, Extreme, Operands<u64>, &mut Env) -> u64)]
pub fn extreme(precision: Precision, which: Extreme, Operands { a, b }: Operands<u64>, env: &mut Env) -> u64 {
    let (mut x, mut y) = (unpack(precision, a, env), unpack(precision, b, env));
    if which.number && (x.kind == Kind::Quiet) != (y.kind == Kind::Quiet) {
        // 静かな NaN を、決して選ばれない無限大に替える。
        let never = unpack(precision, precision.infinity(which.largest), env);
        if x.kind == Kind::Quiet {
            x = never;
        } else {
            y = never;
        }
    }
    if let Some(nan) = nans(precision, &[x, y], env) {
        return nan;
    }
    if x.is_zero() && y.is_zero() {
        let negative = if which.largest { x.value.negative && y.value.negative } else { x.value.negative || y.value.negative };
        return precision.zero(negative);
    }
    let first = match order(precision, x).cmp(&order(precision, y)) {
        Ordering::Greater => which.largest,
        Ordering::Less => !which.largest,
        Ordering::Equal => false,
    };
    let chosen = if first { x } else { y };
    if chosen.is_zero() { precision.zero(chosen.value.negative) } else { chosen.bits }
}
