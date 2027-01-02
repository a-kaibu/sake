//! 浮動小数の演算。

use sake_isa::{Fraction, QuietNan};
use sake_cpu::ieee::Size;
use sake_cpu::RegBits;
use sake_cpu::inst::sse::{Lane, Shift};
use crate::ir::Value;
use super::{Arith, Vector};

/// SSE のスカラーの浮動小数点の作用。
///
/// どれも、MXCSR が既定 (全ての例外を隠し、最も近い値へ丸め、FTZ・DAZ
/// なし) で精度の例外のフラグ (PE) が立っているときだけ、例外のフラグを変えずに済む値 (NaN・無限大・非正規化数の
/// 入力も結果も無く、0 で割らず、下に溢れない) を自ら計算する。他は命令の前の状態で参照実行器へ抜け
/// (`sake_cpu::exec` が MXCSR どおりに計算する)、XMM も MXCSR も変えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    /// ADDSS・SUBSS・MULSS・DIVSS・SQRTSS と SD の形: XMM `dst` の最下位の欄を `dst op src` (SQRT は
    /// `sqrt(src)`) にする。`src` は下位と上位の 32 ビット (単精度は下位だけを使う)。
    Scalar {
        /// 演算。
        op: Arith,
        /// 単精度か倍精度か。
        size: Size,
        /// 書く XMM の番号 (一つ目のオペランド)。
        dst: RegBits,
        /// 二つ目のオペランドの下位 32 ビット。
        low: Value,
        /// 二つ目のオペランドの上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// ADDPS・SUBPD・MULPS・DIVPD・SQRTPS・MINPS・MAXPD などのパックの形: XMM `dst` の全ての欄を、欄ごとに
    /// `dst op src` (SQRT は `sqrt(src)`) にする。`src` は二つ目のオペランドの 32 ビットの欄 (下位から四つ。倍精度は
    /// 二つずつで一つの値)。例外のフラグを変えうる欄が一つでもあれば、命令の前の状態で参照実行器へ抜ける。
    Packed {
        /// 演算。
        op: Arith,
        /// 単精度 (欄が四つ) か倍精度 (欄が二つ) か。
        size: Size,
        /// 書く XMM の番号 (一つ目のオペランド)。
        dst: RegBits,
        /// 二つ目のオペランドの 32 ビットの欄 (下位から)。
        src: [Value; 4],
    },
    /// CVTSI2SS・CVTSI2SD: XMM `dst` の最下位の欄を、符号つきの 32 ビットの整数 `value` を変換した値にする。
    FromInt {
        /// 単精度か倍精度か。
        size: Size,
        /// 書く XMM の番号。
        dst: RegBits,
        /// 変換する整数。
        value: Value,
    },
    /// CVTDQ2PD: XMM `dst` の二つの倍精度の欄を、符号つきの 32 ビットの整数 `values` (下位から) を変換した値にする。
    /// 32 ビットの整数は倍精度で常に正確なので、MXCSR に依らず例外のフラグも変えない。
    FromInts {
        /// 書く XMM の番号。
        dst: RegBits,
        /// 変換する整数 (下位の欄から)。
        values: [Value; 2],
    },
    /// CVTSS2SI・CVTSD2SI (`fraction` が `Cut` なら CVTT の形): 浮動小数点の値を符号つきの 32 ビットの整数にした値を作る
    /// (結果は作用の値)。
    ToInt {
        /// 単精度か倍精度か。
        size: Size,
        /// 0 への切り捨てか (でなければ MXCSR の丸め)。
        fraction: Fraction,
        /// 変換する値の下位 32 ビット。
        low: Value,
        /// 変換する値の上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// CVTPS2PI・CVTTPS2PI (`fraction` が `Cut`) の一方の欄: 二つの単精度の値 `values` (下位から) をまとめて符号つきの 32 ビットの
    /// 整数にし (例外のフラグは両方の分を一度に立てる。#XM で止まるときも x87 は MMX の状態に移る)、`upper` の方を作る (結果は作用の値)。命令はこの作用を欄ごとに
    /// 一つずつ、二つ持つ。
    ToIntPair {
        /// 0 への切り捨てか (でなければ MXCSR の丸め)。
        fraction: Fraction,
        /// 変換する二つの値 (下位の欄から)。
        values: [Value; 2],
        /// 上位の欄の結果を作るか。
        upper: bool,
    },
    /// COMISS・COMISD・UCOMISS・UCOMISD: XMM `a` の最下位の欄を二つ目のオペランドと比べ、命令の後の EFLAGS の STATUS の
    /// ビット (順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF) を作る (結果は作用の値)。
    CompareFlags {
        /// 単精度か倍精度か。
        size: Size,
        /// 静かな NaN でも無効な演算か (COMIS)。
        quiet: QuietNan,
        /// 一つ目のオペランドの XMM の番号。
        a: RegBits,
        /// 二つ目のオペランドの下位 32 ビット。
        low: Value,
        /// 二つ目のオペランドの上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// CVTSS2SD・CVTSD2SS: XMM `dst` の最下位の欄を、大きさ `from` の値をもう一方の大きさに丸めた値にする (上の欄はそのまま)。
    Resize {
        /// 読む値の大きさ。
        from: Size,
        /// 書く XMM の番号。
        dst: RegBits,
        /// 読む値の下位 32 ビット。
        low: Value,
        /// 読む値の上位 32 ビット (単精度では使わない)。
        high: Value,
    },
    /// 128 ビットの演算 (欄ごとの整数の演算、並べ替え・詰め込み、欄の並びの変換): XMM `dst` を `dst` と `src` の演算の結果に
    /// する (変換は `dst` を読まない)。整数の演算は MXCSR を読まず、必ず成功する。
    Vector {
        /// 演算。
        op: Vector,
        /// 書く XMM の番号 (一つ目のオペランド)。
        dst: RegBits,
        /// 二つ目のオペランドの 32 ビットの欄 (下位から)。
        src: [Value; 4],
    },
    /// PSLL・PSRL・PSRA (量は即値か、XMM・メモリの下位 64 ビット): XMM `dst` の幅 `lane` の欄ごとに、64 ビットの量だけずらす (論理
    /// なら欄の幅以上で 0、算術なら符号で埋める)。整数の演算なので MXCSR を読まず、必ず成功する。
    Shift {
        /// 向きと種類。
        op: Shift,
        /// 欄の幅。
        lane: Lane,
        /// 書く XMM の番号。
        dst: RegBits,
        /// ずらす量の下位と上位の 32 ビット。
        count: [Value; 2],
    },
}

impl Float {
    /// 値 (`Node::Load(作用の番号)`) を返す作用か (XMM へは書かない)。でなければ XMM へ書き、値は返さない。
    ///
    /// # 契約
    /// - 後: 整数への変換と COMIS・UCOMIS なら真 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub(crate) const fn yields(self) -> bool {
        match self {
            Float::ToInt { .. } | Float::ToIntPair { .. } | Float::CompareFlags { .. } => true,
            Float::Scalar { .. } | Float::Packed { .. } | Float::FromInt { .. } | Float::FromInts { .. } | Float::Resize { .. } | Float::Vector { .. } | Float::Shift { .. } => false,
        }
    }

    /// 番号で指す XMM (書く XMM。COMIS・UCOMIS は読む一つ目)。
    ///
    /// # 契約
    /// - 拒む: XMM を番号で指さない整数への変換なら `None`
    /// - 後: 書く XMM か、COMIS・UCOMIS の一つ目の XMM @test(smt_finds_a_wrong_transformation)
    #[must_use]
    pub(crate) const fn register(self) -> Option<RegBits> {
        match self {
            Float::ToInt { .. } | Float::ToIntPair { .. } => None,
            Float::CompareFlags { a: reg, .. } | Float::Scalar { dst: reg, .. } | Float::Packed { dst: reg, .. } | Float::FromInt { dst: reg, .. } | Float::FromInts { dst: reg, .. } | Float::Resize { dst: reg, .. } | Float::Vector { dst: reg, .. } | Float::Shift { dst: reg, .. } => Some(reg),
        }
    }
}
