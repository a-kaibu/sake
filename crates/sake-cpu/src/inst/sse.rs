//! SSE・SSE2 の命令の意味定義 (XMM レジスタの形。MMX のレジスタの形は扱わない)。
//!
//! XMM レジスタは 128 ビットで、下位から 32 ビット (単精度・整数) か 64 ビット (倍精度・整数) の欄に分ける。
//! スカラーの演算は最下位の欄だけを計算し、他の欄は一つ目のオペランドのまま残す。

use sake_isa::{Alignment, Fraction, QuietNan};
use crate::ieee::Size;
use crate::inst::MemRef;
use crate::state::{RegBits, RegRef};

/// SSE・SSE2 の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sse {
    /// 128 ビットを動かす (MOVAPS・MOVUPS・MOVAPD・MOVUPD・MOVDQA・MOVDQU・MOVNTPS・MOVNTPD・MOVNTDQ)。
    /// `alignment` が `Sixteen` ならメモリの番地が 16 の倍数でなければ #GP。
    Move {
        /// 揃った番地だけを許す。
        alignment: Alignment,
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: RegBits,
        /// ModRM の r/m (XMM かメモリ)。
        other: Xmm,
    },
    /// MOVSS・MOVSD: レジスタの間なら最下位の欄だけ、メモリから読むなら上の欄を 0、メモリへは最下位の欄だけ。
    MoveScalar {
        /// 欄の大きさ。
        size: Size,
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: RegBits,
        /// ModRM の r/m (XMM かメモリ)。
        other: Xmm,
    },
    /// 64 ビットの半分を動かす。
    MoveHalf {
        /// 形。
        half: Half,
        /// XMM レジスタ。
        xmm: RegBits,
        /// 相手 (読み書きするメモリか、MOVHLPS・MOVLHPS の二つ目のレジスタ)。
        other: Xmm,
    },
    /// MOVD xmm, r/m32 (上を 0)。
    MoveToXmm {
        /// 書く XMM。
        xmm: RegBits,
        /// 読む 32 ビットのレジスタかメモリ。
        src: crate::inst::Place,
    },
    /// MOVD r/m32, xmm (最下位の 32 ビット)。
    MoveFromXmm {
        /// 書く 32 ビットのレジスタかメモリ。
        dst: crate::inst::Place,
        /// 読む XMM。
        xmm: RegBits,
    },
    /// MOVQ xmm, xmm/m64 (下位 64 ビット、上を 0) と MOVQ xmm/m64, xmm (メモリへは 64 ビット、レジスタへは上を 0)。
    MoveQuad {
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: RegBits,
        /// ModRM の r/m (XMM かメモリ)。
        other: Xmm,
    },
    /// MOVNTI m32, r32 (メモリへ書くだけ)。
    StoreInt {
        /// 書くメモリ。
        dst: MemRef,
        /// 書くレジスタ。
        src: RegRef,
    },
    /// 浮動小数点の演算。
    Float {
        /// 演算。
        op: Float,
        /// 欄の並び。
        lanes: Lanes,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// ビットの演算 (128 ビット)。
    Bits {
        /// 演算。
        op: Bits,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// COMISS・COMISD・UCOMISS・UCOMISD: 最下位の欄を比べて ZF・PF・CF を書く (OF・SF・AF は 0)。
    CompareFlags {
        /// 大きさ。
        size: Size,
        /// 静かな NaN でも無効な演算 (COMIS)。
        quiet: QuietNan,
        /// 一つ目。
        a: RegBits,
        /// 二つ目。
        b: Xmm,
    },
    /// 変換で XMM へ書く (整数のレジスタへ書く変換は [`Sse::ConvertToInt`])。
    Convert {
        /// 変換。
        kind: Convert,
        /// 書く XMM。
        dst: RegBits,
        /// 読む元。
        src: Xmm,
    },
    /// CVTSS2SD・CVTSD2SS: 最下位の欄の大きさを変える (上の欄はそのまま)。
    Resize {
        /// 読む欄の大きさ (書く欄はもう一方の大きさ)。
        from: Size,
        /// 書く XMM。
        dst: RegBits,
        /// 読む元。
        src: Xmm,
    },
    /// CVTSI2SS・CVTSI2SD: 32 ビットの整数から最下位の欄へ。
    ConvertFromInt {
        /// 大きさ。
        size: Size,
        /// 書く XMM。
        dst: RegBits,
        /// 読む 32 ビットのレジスタかメモリ。
        src: crate::inst::Place,
    },
    /// CVTSS2SI・CVTSD2SI・CVTTSS2SI・CVTTSD2SI: 最下位の欄から 32 ビットの整数のレジスタへ。
    ConvertToInt {
        /// 大きさ。
        size: Size,
        /// 0 の方向へ切り捨てる (CVTT)。
        fraction: Fraction,
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む元。
        src: Xmm,
    },
    /// 欄ごとの整数の演算。
    Int {
        /// 演算。
        op: Int,
        /// 欄の幅。
        lane: Lane,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// 欄を並べ替える・混ぜる・詰める演算。
    Mix {
        /// 演算。
        op: Mix,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// 欄ごとのシフト (欄の幅を越える量は、論理なら 0、算術なら符号で埋める)。
    Shift {
        /// 向き。
        op: Shift,
        /// 欄の幅。
        lane: Lane,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 量。
        count: Count,
    },
    /// PSLLDQ・PSRLDQ: 128 ビットをバイト単位でずらす (16 以上は全て 0)。
    ShiftBytes {
        /// 左へずらす。
        left: bool,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// バイト数。
        count: u8,
    },
    /// 即値で欄を選ぶ並べ替え。
    Shuffle {
        /// 形。
        kind: Shuffle,
        /// 即値。
        order: u8,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// MOVMSKPS・MOVMSKPD・PMOVMSKB: 欄の最上位のビットを集めて 32 ビットのレジスタへ (上は 0)。
    MoveMask {
        /// 欄の幅 (D は MOVMSKPS、Q は MOVMSKPD、B は PMOVMSKB)。
        lane: Lane,
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む XMM。
        src: RegBits,
    },
    /// PEXTRW: 16 ビットの欄 (即値の下位 3 ビット) を 32 ビットのレジスタへ (上は 0)。
    ExtractWord {
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む XMM。
        src: RegBits,
        /// 欄。
        index: u8,
    },
    /// PINSRW: 32 ビットのレジスタの下位 16 ビットかメモリの 16 ビットを欄 (即値の下位 3 ビット) へ。
    InsertWord {
        /// 書く XMM。
        dst: RegBits,
        /// 読むレジスタかメモリ。
        src: crate::inst::Place,
        /// 欄。
        index: u8,
    },
    /// MASKMOVDQU: 二つ目のバイトの最上位のビットが立つバイトだけ、一つ目のバイトを DS:EDI (セグメントの上書きと
    /// 番地の幅に従う) へ書く。
    MaskedStore {
        /// 書くバイト。
        src: RegBits,
        /// 選ぶ印。
        mask: RegBits,
        /// 書く先 (基底 EDI のメモリのオペランド)。
        at: MemRef,
    },
    /// LDMXCSR: メモリの 32 ビットを MXCSR へ (予約のビットが立っていれば #GP)。
    LoadControl(MemRef),
    /// STMXCSR: MXCSR をメモリへ。
    StoreControl(MemRef),
    /// FXSAVE: x87 と SSE の状態を 512 バイトの像としてメモリへ (番地が 16 の倍数でなければ #GP)。
    SaveAll(MemRef),
    /// FXRSTOR: 512 バイトの像から x87 と SSE の状態を戻す (番地が 16 の倍数でなければ #GP、MXCSR の予約のビットが立っていれば #GP)。
    RestoreAll(MemRef),
    /// SSE3 の演算 ([`Sse3`])。
    Sse3 {
        /// 演算。
        op: Sse3,
        /// 一つ目のオペランドで結果を書くレジスタ。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// PREFETCH*・LFENCE・MFENCE・SFENCE: 一つの CPU の上の結果は変わらない (PREFETCH の番地は読めなくても例外にならない)。
    Hint,
    /// CLFLUSH: キャッシュの行を書き戻す。一つの CPU の上の結果は変わらないが、番地を読めなければ読み出しと同じ例外。
    Flush(MemRef),
}

#[cfg(test)]
mod tests;

mod float;
pub use self::float::{Xmm, Lanes, Float, Predicate};
mod int;
pub use self::int::{Bits, Convert, Lane, Int, Mix, Shift, Binary, Count, Shuffle, Way, Half};
mod sse3;
pub use self::sse3::Sse3;
mod extended;
pub use self::extended::{AesRound, Blend, Choice, Combine, Element, Extended, Pair, Widening};
