//! x87 の演算の番号。

use sake_cpu::f80::Integer;

/// 計算の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// 足し算 (制御語の精度と丸め)。
    Add,
    /// 引き算。
    Sub,
    /// 掛け算。
    Mul,
    /// 割り算。
    Div,
    /// 平方根。
    Sqrt,
    /// 整数への丸め (FRNDINT)。
    Round,
    /// 比べる (FCOM。静かな NaN も無効な演算)。
    Compare,
    /// 比べる (FUCOM。静かな NaN は無効な演算でない)。
    CompareQuiet,
    /// 単精度のビット (一つ目の値の仮数の下位 32 ビット) から。
    FromSingle,
    /// 倍精度のビット (一つ目の値の仮数) から。
    FromDouble,
    /// 符号つき 16 ビットの整数 (一つ目の値の仮数の下位 16 ビット) から。
    FromShort,
    /// 符号つき 32 ビットの整数 (下位 32 ビット) から。
    FromWord,
    /// 符号つき 64 ビットの整数 (一つ目の値の仮数) から。
    FromInteger,
    /// 単精度のビットへ。
    ToSingle,
    /// 倍精度のビットへ。
    ToDouble,
    /// 整数へ (制御語の丸め)。
    ToInteger(Integer),
    /// 整数へ (0 への切り捨て、FISTTP)。
    Truncate(Integer),
    /// 2 の (0 へ向けて丸めた二つ目の値) 乗を掛ける (FSCALE)。
    Scale,
    /// 2^x − 1 (F2XM1)。
    Exp2Minus1,
    /// 二つ目の値 × log2(一つ目の値) (FYL2X)。
    Log2,
    /// 二つ目の値 × log2(一つ目の値 + 1) (FYL2XP1)。
    Log2Plus1,
    /// 二つ目の値 / 一つ目の値 の逆正接 (FPATAN)。
    Atan,
    /// 正弦 (FSIN)。
    Sin,
    /// 余弦 (FCOS)。
    Cos,
    /// 正接 (FPTAN の一つ目の結果)。
    Tan,
    /// 指数 (FXTRACT の ST(0) に入れる値)。
    Exponent,
    /// 仮数 (FXTRACT の積む値)。
    Significand,
    /// 0 へ向けて丸めた商の余り (FPREM)。
    Remainder,
    /// 最も近い整数へ丸めた商の余り (FPREM1)。
    RemainderNearest,
    /// 値の種類と符号 (FXAM)。
    Examine,
    /// f64 の形のブロックが遅延した C1 (制御語の代わりに演算の番号 [`LazyC1::code`]、二つの値の仮数に倍精度のビット)。
    LazyC1,
}

impl Op {
    /// 全ての演算。
    pub const ALL: [Op; 35] = [
        Op::Add,
        Op::Sub,
        Op::Mul,
        Op::Div,
        Op::Sqrt,
        Op::Round,
        Op::Compare,
        Op::CompareQuiet,
        Op::FromSingle,
        Op::FromDouble,
        Op::FromShort,
        Op::FromWord,
        Op::FromInteger,
        Op::ToSingle,
        Op::ToDouble,
        Op::ToInteger(Integer::I16),
        Op::ToInteger(Integer::I32),
        Op::ToInteger(Integer::I64),
        Op::Truncate(Integer::I16),
        Op::Truncate(Integer::I32),
        Op::Truncate(Integer::I64),
        Op::Scale,
        Op::Exp2Minus1,
        Op::Log2,
        Op::Log2Plus1,
        Op::Atan,
        Op::Sin,
        Op::Cos,
        Op::Tan,
        Op::Exponent,
        Op::Significand,
        Op::Remainder,
        Op::RemainderNearest,
        Op::Examine,
        Op::LazyC1,
    ];

    /// 口に渡す番号。
    ///
    /// # 契約
    /// - 後: [`Op::ALL`] の中の位置 @test(float_numbers_round_trip)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v < 35})]
    pub const fn number(self) -> u32 {
        match self {
            Op::Add => 0,
            Op::Sub => 1,
            Op::Mul => 2,
            Op::Div => 3,
            Op::Sqrt => 4,
            Op::Round => 5,
            Op::Compare => 6,
            Op::CompareQuiet => 7,
            Op::FromSingle => 8,
            Op::FromDouble => 9,
            Op::FromShort => 10,
            Op::FromWord => 11,
            Op::FromInteger => 12,
            Op::ToSingle => 13,
            Op::ToDouble => 14,
            Op::ToInteger(Integer::I16) => 15,
            Op::ToInteger(Integer::I32) => 16,
            Op::ToInteger(Integer::I64) => 17,
            Op::Truncate(Integer::I16) => 18,
            Op::Truncate(Integer::I32) => 19,
            Op::Truncate(Integer::I64) => 20,
            Op::Scale => 21,
            Op::Exp2Minus1 => 22,
            Op::Log2 => 23,
            Op::Log2Plus1 => 24,
            Op::Atan => 25,
            Op::Sin => 26,
            Op::Cos => 27,
            Op::Tan => 28,
            Op::Exponent => 29,
            Op::Significand => 30,
            Op::Remainder => 31,
            Op::RemainderNearest => 32,
            Op::Examine => 33,
            Op::LazyC1 => 34,
        }
    }

    /// 番号から戻す。
    ///
    /// # 契約
    /// - 拒む: 知らない番号なら `None`
    /// - 後: 番号 `number` の演算 ([`Op::number`] の逆) @test(float_numbers_round_trip)
    #[must_use]
    pub fn from_number(number: u32) -> Option<Op> {
        Op::ALL.get(usize::try_from(number).ok()?).copied()
    }
}
