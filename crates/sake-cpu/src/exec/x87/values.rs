//! 演算の値と、オペランドの例外。

use crate::f80::{Class, Exceptions, F80, Integer, Precision, Rounded, Rounding};
use crate::inst::x87::{Arith, Constant, MoveIf};
use crate::state::Flags;
use super::{QUIET};

/// 定数の値 (指数、0 へ向けて丸めた仮数、最も近い値への丸めで切り上げるか)。x87 は定数を 66 ビットで
/// 持ち、制御語の丸めの方向で 64 ビットへ丸める (精度の制御は効かない。不正確は知らせない)。
///
/// # 契約
/// - 後: 定数 `constant` の (指数、0 へ向けて丸めた 64 ビットの仮数、最も近い値への丸めで切り上げるか) @test(x87_instructions_match_the_real_cpu)
pub(super) const fn constant(constant: Constant) -> (u16, u64, bool) {
    match constant {
        Constant::One => (0x3FFF, 1 << 63, false),
        Constant::Log2Ten => (0x4000, 0xD49A_784B_CD1B_8AFE, false),
        Constant::Log2E => (0x3FFF, 0xB8AA_3B29_5C17_F0BB, true),
        Constant::Pi => (0x4000, 0xC90F_DAA2_2168_C234, true),
        Constant::Log10Two => (0x3FFD, 0x9A20_9A84_FBCF_F798, true),
        Constant::Ln2 => (0x3FFE, 0xB172_17F7_D1CF_79AB, true),
        Constant::Zero => (0, 0, false),
    }
}

impl Constant {
    /// 方向 `rounding` で 64 ビットの仮数へ丸めた値。
    ///
    /// # 契約
    /// - 後: 定数を方向 `rounding` で 64 ビットの仮数へ丸めた値 (精度の制御は効かない) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn value(self, rounding: Rounding) -> F80 {
        let (sign_exponent, significand, nearest_up) = constant(self);
        let exact = matches!(self, Constant::One | Constant::Zero);
        let up = match rounding {
            Rounding::Nearest => nearest_up,
            Rounding::Up => !exact,
            Rounding::Down | Rounding::Zero => false,
        };
        F80 { significand: if up { significand.wrapping_add(1) } else { significand }, sign_exponent }
    }
}

/// # 契約
/// - 後: 演算 `op` を `a` (ST(0) か行き先) と `b` に精度 `precision`・方向 `rounding` で施した丸めた結果。逆の形 (SubR・DivR) は向きを入れ替える @test(x87_instructions_match_the_real_cpu)
pub(super) fn arith(op: Arith, a: F80, b: F80, precision: Precision, rounding: Rounding) -> Rounded {
    match op {
        Arith::Add => a.add(b, precision, rounding),
        Arith::Mul => a.mul(b, precision, rounding),
        Arith::Sub => a.sub(b, precision, rounding),
        Arith::SubR => b.sub(a, precision, rounding),
        Arith::Div => a.div(b, precision, rounding),
        Arith::DivR => b.div(a, precision, rounding),
    }
}

/// ST(0) の値 `a` と、読んだ相手 `b` (メモリの値なら変換で起きた例外が `exceptions`) の演算 `op` を、例外を隠したときの
/// 振る舞いで計算する。メモリの SNaN は静かにせずに演算へ渡す (二つの NaN の規則は、SNaN と静かな NaN を区別する)。
///
/// # 契約
/// - 後: 丸めた結果と、変換で起きた例外のうち演算に入るもの @test(x87_instructions_match_the_real_cpu)
#[must_use]
pub fn arith_loaded(op: Arith, a: F80, b: F80, exceptions: Exceptions, precision: Precision, rounding: Rounding) -> (Rounded, Exceptions) {
    let b = if exceptions.contains(Exceptions::INVALID) { F80 { significand: b.significand & !QUIET, ..b } } else { b };
    (arith(op, a, b, precision, rounding), operand_exceptions(exceptions, Some(op), a, b))
}

/// メモリの相手の変換で起きた例外のうち、演算 `op` (比べるなら `None`) に入るもの。どちらかが NaN か
/// 受け付けない形なら、演算は NaN の規則か無効な演算になり、非正規化数 (DE) は知らせない。0 で割るときも
/// 知らせない (どちらも実機で確かめた。80 ビットの値の非正規化数は [`F80`] の演算が同じ規則で扱う)。
///
/// # 契約
/// - 後: どちらかが NaN か受け付けない形か、0 で割るなら DE を除いた `exceptions`、それ以外は `exceptions` のまま @test(x87_instructions_match_the_real_cpu)
pub(super) fn operand_exceptions(exceptions: Exceptions, op: Option<Arith>, a: F80, b: F80) -> Exceptions {
    let nan = |value: F80| value.is_nan() || value.class() == Class::Unsupported;
    let zero_divide = match op {
        Some(Arith::Div) => b.class() == Class::Zero,
        Some(Arith::DivR) => a.class() == Class::Zero,
        Some(Arith::Add | Arith::Mul | Arith::Sub | Arith::SubR) | None => false,
    };
    if nan(a) || nan(b) || zero_divide { exceptions.without_denormal() } else { exceptions }
}

/// 整数の幅のバイト数。
#[flux_rs::spec(fn(Integer[@i]) -> usize[if i == Integer::I16 { 2 } else if i == Integer::I32 { 4 } else { 8 }])]
pub(super) const fn int_bytes(integer: Integer) -> usize {
    match integer {
        Integer::I16 => 2,
        Integer::I32 => 4,
        Integer::I64 => 8,
    }
}

/// FCMOVcc の条件が成り立つか。
///
/// # 契約
/// - 後: FCMOVcc の条件 `cond` が EFLAGS `flags` の CF・ZF・PF で成り立つか @test(x87_instructions_match_the_real_cpu)
pub(super) const fn holds(cond: MoveIf, flags: Flags) -> bool {
    let (cf, zf, pf) = (flags.any(Flags::CF), flags.any(Flags::ZF), flags.any(Flags::PF));
    match cond {
        MoveIf::Below => cf,
        MoveIf::Equal => zf,
        MoveIf::BelowEqual => cf || zf,
        MoveIf::Unordered => pf,
        MoveIf::NotBelow => !cf,
        MoveIf::NotEqual => !zf,
        MoveIf::NotBelowEqual => !cf && !zf,
        MoveIf::NotUnordered => !pf,
    }
}
