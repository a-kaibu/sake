//! 値の演算: 二つの引数 ([`Bin`])・一つの引数 ([`Un`])・二語の被除数の割り算 ([`Wide`])。

use sake_cpu::alu::DivideError;

use crate::isa::Word;

listed! {
/// 一語 ([`Word`]、32 か 64 ビット) の二項演算。シフトの量は一語のビットの数で割った余り。比較は 0 か 1。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bin {
    /// 和 (2 の一語のビット数乗を法とする)。
    Add,
    /// 差 (2 の一語のビット数乗を法とする)。
    Sub,
    /// ビットごとの積。
    And,
    /// ビットごとの和。
    Or,
    /// ビットごとの排他的和。
    Xor,
    /// 左シフト。
    Shl,
    /// 論理右シフト。
    Shr,
    /// 算術右シフト。
    Sar,
    /// 等しければ 1。
    Eq,
    /// 符号なしで小さければ 1。
    Ult,
    /// 符号つきで小さければ 1。
    Slt,
    /// 積 (2 の一語のビット数乗を法とする)。
    Mul,
    /// 符号つきの二語の積の上位の一語。
    MulHigh,
    /// 符号なしの二語の積の上位の一語。
    MulHighU,
}
}

impl Bin {
    /// 共有表のハッシュへ入れるための、種類ごとに違う小さい番号。
    pub(crate) const fn code(self) -> u64 {
        match self {
            Bin::Add => 0,
            Bin::Sub => 1,
            Bin::And => 2,
            Bin::Or => 3,
            Bin::Xor => 4,
            Bin::Shl => 5,
            Bin::Shr => 6,
            Bin::Sar => 7,
            Bin::Eq => 8,
            Bin::Ult => 9,
            Bin::Slt => 10,
            Bin::Mul => 11,
            Bin::MulHigh => 12,
            Bin::MulHighU => 13,
        }
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 一語の演算の値 (和・差・積は 2 の一語のビット数乗を法とし、上位の積は二語の積の上位の一語、シフトの量は一語のビットの数で割った余り、比較は 0 か 1) @test(smt_operations_mean_what_eval_computes) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    pub fn apply<W: Word>(self, a: W, b: W) -> W {
        match self {
            Bin::Add => a.wrapping_add(b),
            Bin::Sub => a.wrapping_sub(b),
            Bin::And => a & b,
            Bin::Or => a | b,
            Bin::Xor => a ^ b,
            // 量は下位 32 ビットを一語のビットの数 (2 の冪) で割った余りで、一語の全体を割った余りと同じ。
            Bin::Shl => a.wrapping_shl(b.low()),
            Bin::Shr => a.wrapping_shr(b.low()),
            Bin::Sar => a.wrapping_sar(b.low()),
            Bin::Eq => bit(a == b),
            Bin::Ult => bit(a < b),
            Bin::Slt => bit(a.signed() < b.signed()),
            Bin::Mul => a.wrapping_mul(b),
            // 二語の積は 128 ビットに収まる。
            Bin::MulHigh => W::truncate(a.signed().wrapping_mul(b.signed()).wrapping_shr(W::BITS).cast_unsigned()),
            Bin::MulHighU => W::truncate(a.into().wrapping_mul(b.into()).wrapping_shr(W::BITS)),
        }
    }

    /// 二つの引数を入れ替えても値が変わらないか。
    ///
    /// # 契約
    /// - 後: 二つの引数を入れ替えても値が変わらないか (和・ビットごとの積と和・排他的和・等しい・積・上位の積) @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub(crate) const fn commutes(self) -> bool {
        match self {
            Bin::Add | Bin::And | Bin::Or | Bin::Xor | Bin::Eq | Bin::Mul | Bin::MulHigh | Bin::MulHighU => true,
            Bin::Sub | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Ult | Bin::Slt => false,
        }
    }
}

listed! {
/// 一語の単項演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Un {
    /// 下から続く 0 のビットの数 (0 なら一語のビットの数)。
    Ctz,
    /// 上から続く 0 のビットの数 (0 なら一語のビットの数)。
    Clz,
}
}

impl Un {
    /// 共有表のハッシュへ入れるための、種類ごとに違う小さい番号。
    pub(crate) const fn code(self) -> u64 {
        match self {
            Un::Ctz => 0,
            Un::Clz => 1,
        }
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 下か上から続く 0 のビットの数 (0 なら一語のビットの数、Wasm の ctz・clz と同じ) @test(smt_operations_mean_what_eval_computes)
    #[must_use]
    pub fn apply<W: Word>(self, a: W) -> W {
        W::from(match self {
            Un::Ctz => a.trailing_zeros(),
            Un::Clz => a.leading_zeros(),
        })
    }
}

listed! {
/// 二語を一語で割る演算 (`hi:lo` を `divisor` で割る。x86 の DIV・IDIV の一語の形)。
///
/// 0 で割るか商が一語に収まらない
/// 入力 (x86 では #DE) では商と余りは 0、溢れの判定は
/// 0 で割るときは 0 (0 で割ることは `divisor == 0` で別に問う)。商の無い入力の商と余りは、生成した Wasm では別の値になりうるので、
/// 持ち上げはその値を状態に出さない (先に抜けるか、[`Node::Select`](super::Node::Select) で別の値を選ぶ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wide {
    /// 符号なしの商。
    DivU,
    /// 符号なしの余り。
    RemU,
    /// 符号つきの商 (0 の方向へ丸める)。
    DivS,
    /// 符号つきの余り (被除数と同じ符号)。
    RemS,
    /// 符号なしの商が一語に収まらなければ 1 (除数が 0 なら 0)。
    OverU,
    /// 符号つきの商が一語に収まらなければ 1 (除数が 0 なら 0)。
    OverS,
}
}

impl Wide {
    /// 共有表のハッシュへ入れるための、種類ごとに違う小さい番号。
    pub(crate) const fn code(self) -> u64 {
        match self {
            Wide::DivU => 0,
            Wide::RemU => 1,
            Wide::DivS => 2,
            Wide::RemS => 3,
            Wide::OverU => 4,
            Wide::OverS => 5,
        }
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: `hi:lo` を `divisor` で割った商・余り (0 で割るか商が一語に収まらない入力では 0)、または商が収まらないか (除数が 0 なら 0)。sake-cpu の alu::div・alu::idiv (32 ビット) と同じ @test(smt_operations_mean_what_eval_computes) @test(word_operations_mean_what_their_wide_forms_compute)
    #[must_use]
    pub fn apply<W: Word>(self, hi: W, lo: W, divisor: W) -> W {
        let result = match self {
            Wide::DivU | Wide::RemU | Wide::OverU => divide_unsigned(hi, lo, divisor),
            Wide::DivS | Wide::RemS | Wide::OverS => divide_signed(hi, lo, divisor),
        };
        match (self, result) {
            (Wide::DivU | Wide::DivS, Ok((quotient, _))) => quotient,
            (Wide::RemU | Wide::RemS, Ok((_, remainder))) => remainder,
            (Wide::OverU | Wide::OverS, Err(DivideError::Overflow)) => W::from(1),
            (Wide::DivU | Wide::DivS | Wide::RemU | Wide::RemS, Err(_)) | (Wide::OverU | Wide::OverS, Ok(_) | Err(DivideError::ByZero)) => W::from(0),
        }
    }
}

/// 二語 `hi:lo` の 128 ビットの値。
fn join<W: Word>(hi: W, lo: W) -> u128 {
    hi.into().wrapping_shl(W::BITS) | lo.into()
}

/// 符号なしの `hi:lo / divisor` の商と余り。
fn divide_unsigned<W: Word>(hi: W, lo: W, divisor: W) -> Result<(W, W), DivideError> {
    let (dividend, divisor): (u128, u128) = (join(hi, lo), divisor.into());
    let (Some(quotient), Some(remainder)) = (dividend.checked_div(divisor), dividend.checked_rem(divisor)) else { return Err(DivideError::ByZero) };
    let low = W::truncate(quotient);
    if low.into() == quotient { Ok((low, W::truncate(remainder))) } else { Err(DivideError::Overflow) }
}

/// 符号つきの `hi:lo / divisor` の商 (0 の方向へ丸める) と余り (被除数と同じ符号)。
fn divide_signed<W: Word>(hi: W, lo: W, divisor: W) -> Result<(W, W), DivideError> {
    let divisor = divisor.signed();
    if divisor == 0 {
        return Err(DivideError::ByZero);
    }
    // 上位の語の符号を 128 ビットへ広げてから下位の語を合わせる。
    let dividend = hi.signed().wrapping_shl(W::BITS) | lo.into().cast_signed();
    // 128 ビットの最小の値を -1 で割る商だけは 128 ビットにも収まらない。
    let (Some(quotient), Some(remainder)) = (dividend.checked_div(divisor), dividend.checked_rem(divisor)) else { return Err(DivideError::Overflow) };
    let low = W::truncate(quotient.cast_unsigned());
    if low.signed() == quotient { Ok((low, W::truncate(remainder.cast_unsigned()))) } else { Err(DivideError::Overflow) }
}

/// 真なら 1。
///
/// # 契約
/// - 後: `condition` が真なら 1、偽なら 0 @test(smt_operations_mean_what_eval_computes)
fn bit<W: Word>(condition: bool) -> W {
    W::from(u32::from(condition))
}
