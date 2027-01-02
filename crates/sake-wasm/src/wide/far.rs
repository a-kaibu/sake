//! Wasm の外で求める演算。

use sake_isa::Operands;
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Bin, Wide};
use sake_ssa::isa::LazyFlags;
use super::{Target};

/// Wasm の一つの命令では書けない演算。ブロックは `env.compute(番号, a, b, c)` で呼び、答え ([`answer`]) は sake-ssa の
/// 評価と同じ関数が作る (意味を二か所に書かない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Far {
    /// 符号つきの積 a × b の上位の一語。
    MulHigh,
    /// 符号なしの積 a × b の上位の一語。
    MulHighU,
    /// 二語 a:b を c で割る演算。
    Wide(Wide),
    /// 遅延したフラグ (演算の番号)。a と b が引数、c が前の EFLAGS。
    Flags(u32),
}

/// [`Far::Wide`] の最初の番号。
pub(super) const WIDE: u32 = 2;

/// [`Far::Flags`] の番号に足す数。
pub(super) const FLAGS: u32 = 64;

impl Far {
    /// 番号。
    ///
    /// # 契約
    /// - 後: 演算ごとに違う番号 @test(far_codes_round_trip)
    #[must_use]
    pub fn code(self) -> u32 {
        match self {
            Far::MulHigh => 0,
            Far::MulHighU => 1,
            Far::Wide(op) => (WIDE..).zip(Wide::ALL).find(|(_, other)| *other == op).map(|(code, _)| code).absent(Absent::NotFound, u32::MAX),
            Far::Flags(op) => op.saturating_add(FLAGS),
        }
    }

    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 拒む: 演算の番号でなければ `None`
    /// - 後: [`Far::code`] の逆 @test(far_codes_round_trip)
    #[must_use]
    pub fn from_code(code: u32) -> Option<Far> {
        match code {
            0 => Some(Far::MulHigh),
            1 => Some(Far::MulHighU),
            FLAGS.. => code.checked_sub(FLAGS).map(Far::Flags),
            WIDE..FLAGS => (WIDE..).zip(Wide::ALL).find(|(other, _)| *other == code).map(|(_, op)| Far::Wide(op)),
        }
    }
}

/// `env.compute(code, a, b, c)` の答え。
///
/// # 契約
/// - 拒む: 演算の番号でなければ `None`
/// - 後: sake-ssa の評価と同じ値 @test(x64_modules_run_the_same_as_the_reference)
#[must_use]
pub fn answer<M: Target>(code: u32, values: [u64; 3]) -> Option<u64> {
    let [a, b, c] = values;
    match Far::from_code(code)? {
        Far::MulHigh => Some(Bin::MulHigh.apply(a, b)),
        Far::MulHighU => Some(Bin::MulHighU.apply(a, b)),
        Far::Wide(op) => Some(op.apply(a, b, c)),
        Far::Flags(op) => {
            let prior = u32::try_from(c & u64::from(u32::MAX)).ok()?;
            Some(u64::from(M::LazyOp::from_code(op)?.flags(Operands { a, b }, prior)))
        }
    }
}
