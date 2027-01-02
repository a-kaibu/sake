//! SSE・SSE2・SSSE3・SSE4.1 の命令の意味定義。演算の種類と計算は sake-cpu のものを使い、レジスタの数・番地・汎用レジスタの幅だけが違う。

mod strings;
pub use strings::{Lengths, StringCompare, StringOutput};

use sake_cpu::ieee::Size;
use sake_isa::{Alignment, Fraction};
pub use sake_cpu::inst::sse::{Binary, Blend, Choice, Combine, Element, Extended, Half, Lane, Lanes, Pair, Shift, Way, Widening};

use crate::inst::{MemRef, Place};
use crate::state::{Reg, Width, XmmReg};

/// XMM レジスタかメモリのオペランド (ModRM の r/m の側)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xmm {
    /// レジスタ。
    Reg(XmmReg),
    /// メモリ。
    Mem(MemRef),
}

/// SSE・SSE2・SSSE3・SSE4.1 の命令 (MM レジスタに触れるものを除く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sse {
    /// 128 ビットを動かす (MOVAPS・MOVUPS・MOVDQA・MOVDQU・MOVNTPS など)。
    Move {
        /// メモリの番地が 16 の倍数でなければ #GP。
        alignment: Alignment,
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: XmmReg,
        /// ModRM の r/m。
        other: Xmm,
    },
    /// MOVSS・MOVSD: レジスタの間なら最下位の欄だけ、メモリから読むなら上を 0、メモリへは最下位の欄だけ。
    MoveScalar {
        /// 欄の大きさ。
        size: Size,
        /// 向き。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: XmmReg,
        /// ModRM の r/m。
        other: Xmm,
    },
    /// 64 ビットの半分を動かす (MOVLPS・MOVHPS・MOVHLPS・MOVLHPS など)。
    MoveHalf {
        /// 形。
        half: Half,
        /// XMM レジスタ。
        xmm: XmmReg,
        /// 相手 (読み書きするメモリか、MOVHLPS・MOVLHPS の二つ目のレジスタ)。
        other: Xmm,
    },
    /// MOVQ: 下の 64 ビット。書く先がレジスタなら上を 0 にする。
    MoveQuad {
        /// 向き。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: XmmReg,
        /// ModRM の r/m。
        other: Xmm,
    },
    /// MOVD・MOVQ xmm, r/m: 汎用レジスタかメモリから (上を 0)。
    FromInt {
        /// 幅 (32 か 64)。
        width: Width,
        /// 書く XMM。
        xmm: XmmReg,
        /// 読む場所。
        src: Place,
    },
    /// MOVD・MOVQ r/m, xmm: 汎用レジスタかメモリへ。
    ToInt {
        /// 幅 (32 か 64)。
        width: Width,
        /// 書く場所。
        dst: Place,
        /// 読む XMM。
        xmm: XmmReg,
    },
    /// 二つの値から一つを作る演算。
    Binary {
        /// 演算。
        op: Binary,
        /// 一つ目のオペランドと結果。
        dst: XmmReg,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// SSSE3・SSE4.1 の、二つの値から一つを作る整数の演算。
    Extended {
        /// 演算。
        op: Extended,
        /// 一つ目のオペランドと結果。
        dst: XmmReg,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// 即値の数だけの、欄ごとのシフト。
    Shift {
        /// 向き。
        op: Shift,
        /// 欄の幅。
        lane: Lane,
        /// 読んで書く XMM。
        dst: XmmReg,
        /// 数。
        count: u8,
    },
    /// PSLLDQ・PSRLDQ: 128 ビットをバイト単位でずらす。
    ShiftBytes {
        /// 左へずらす。
        left: bool,
        /// 読んで書く XMM。
        dst: XmmReg,
        /// バイト数 (16 以上は全て 0)。
        count: u8,
    },
    /// COMISS・COMISD (`signaling`)・UCOMISS・UCOMISD: 最下位の欄を比べて ZF・PF・CF を書く (OF・SF・AF は 0)。
    CompareFlags {
        /// 大きさ。
        size: Size,
        /// 静かな NaN でも無効な演算 (COMIS)。
        signaling: bool,
        /// 一つ目。
        a: XmmReg,
        /// 二つ目。
        b: Xmm,
    },
    /// CVTSI2SS・CVTSI2SD: 符号つきの整数から最下位の欄へ。
    ConvertFromInt {
        /// 欄の大きさ。
        size: Size,
        /// 整数の幅 (32 か 64)。
        width: Width,
        /// 書く XMM。
        dst: XmmReg,
        /// 読む場所。
        src: Place,
    },
    /// CVTSS2SI・CVTSD2SI・CVTTSS2SI・CVTTSD2SI: 最下位の欄から符号つきの整数へ。
    ConvertToInt {
        /// 欄の大きさ。
        size: Size,
        /// 0 の方向へ切り捨てる (CVTT)。
        fraction: Fraction,
        /// 整数の幅。
        width: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// 読む元。
        src: Xmm,
    },
    /// MOVMSKPS・MOVMSKPD・PMOVMSKB: 欄の最上位のビットを集めてレジスタへ (上は 0)。
    MoveMask {
        /// 欄の幅。
        lane: Lane,
        /// 書くレジスタ。
        dst: Reg,
        /// 読む XMM。
        src: XmmReg,
    },
    /// PEXTRW: 16 ビットの欄をレジスタへ (上は 0)。
    ExtractWord {
        /// 書くレジスタ。
        dst: Reg,
        /// 読む XMM。
        src: XmmReg,
        /// 欄 (下の 3 ビット)。
        index: u8,
    },
    /// PINSRB・PINSRW・PINSRD・PINSRQ: レジスタの下の欄の大きさかメモリを欄へ。
    Insert {
        /// 欄の幅。
        lane: Lane,
        /// 書く XMM。
        dst: XmmReg,
        /// 読む場所。
        src: Place,
        /// 欄 (欄の数で割った余り)。
        index: u8,
    },
    /// PEXTRB・PEXTRW・PEXTRD・PEXTRQ・EXTRACTPS (0x0F 0x3A の形): 欄をレジスタ (上は 0) かメモリへ。
    Extract {
        /// 欄の幅。
        lane: Lane,
        /// 書く場所。
        dst: Place,
        /// 読む XMM。
        src: XmmReg,
        /// 欄 (欄の数で割った余り)。
        index: u8,
    },
    /// PBLENDVB・BLENDVPS・BLENDVPD: XMM0 の欄の最上位のビットが立つ欄を二つ目から取る。
    BlendBySign {
        /// 欄の幅。
        choice: Choice,
        /// 一つ目のオペランドと結果。
        dst: XmmReg,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// ROUNDPS・ROUNDPD・ROUNDSS・ROUNDSD: 二つ目の欄を整数の値へ丸める。
    Round {
        /// 欄の並び。
        lanes: Lanes,
        /// 即値 (方向と、不正確を起こすか)。
        control: u8,
        /// 一つ目のオペランドと結果。
        dst: XmmReg,
        /// 丸める値。
        src: Xmm,
    },
    /// DPPS・DPPD: 即値が選ぶ欄の内積。
    DotProduct {
        /// 欄の大きさ。
        size: Size,
        /// 即値 (掛ける欄と置く欄)。
        control: u8,
        /// 一つ目のオペランドと結果。
        dst: XmmReg,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// PCMPxSTRx。
    CompareStrings(StringCompare),
    /// PTEST: 二つの論理積と、一つ目の否定との論理積が 0 かでフラグを書く。
    Test {
        /// 一つ目。
        a: XmmReg,
        /// 二つ目。
        b: Xmm,
    },
    /// MASKMOVDQU: `mask` の最上位のビットが立つバイトだけを [RDI] へ書く。
    MaskedStore {
        /// 書くバイト。
        src: XmmReg,
        /// 選ぶ印。
        mask: XmmReg,
        /// 書く先 (基準は RDI)。
        at: MemRef,
    },
    /// x87・MXCSR・XMM の像をメモリへ書く (FXSAVE)。
    SaveAll {
        /// 像の場所。
        mem: MemRef,
        /// FIP・FDP を 64 ビットで書くか (REX.W)。
        wide: bool,
    },
    /// メモリの像から x87・MXCSR・XMM を読む (FXRSTOR)。
    RestoreAll {
        /// 像の場所。
        mem: MemRef,
        /// FIP・FDP を 64 ビットで読むか (REX.W)。
        wide: bool,
    },
    /// LDMXCSR: メモリの 32 ビットを MXCSR へ (予約のビットが立っていれば #GP)。
    LoadControl(MemRef),
    /// STMXCSR: MXCSR をメモリへ。
    StoreControl(MemRef),
    /// CLFLUSH: 一つの CPU の上の結果は変わらないが、番地を読めなければ読み出しと同じ例外。
    Flush(MemRef),
    /// 順序の柵 (LFENCE・MFENCE・SFENCE)。参照実行器は命令を順に行うので、何も変えない。
    Fence,
}

impl Sse {
    /// 明示のメモリのオペランド (MASKMOVDQU の書く先を含む)。
    ///
    /// # 契約
    /// - 後: 読み書きするメモリがあればその番地 @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn memory(self) -> Option<MemRef> {
        match self {
            Sse::Move { other: operand, .. }
            | Sse::MoveScalar { other: operand, .. }
            | Sse::MoveHalf { other: operand, .. }
            | Sse::MoveQuad { other: operand, .. }
            | Sse::Binary { src: operand, .. }
            | Sse::Extended { src: operand, .. }
            | Sse::BlendBySign { src: operand, .. }
            | Sse::Round { src: operand, .. }
            | Sse::DotProduct { src: operand, .. }
            | Sse::Test { b: operand, .. }
            | Sse::CompareStrings(StringCompare { b: operand, .. })
            | Sse::CompareFlags { b: operand, .. }
            | Sse::ConvertToInt { src: operand, .. } => match operand {
                Xmm::Mem(mem) => Some(mem),
                Xmm::Reg(_) => None,
            },
            Sse::FromInt { src: place, .. } | Sse::ToInt { dst: place, .. } | Sse::ConvertFromInt { src: place, .. } | Sse::Insert { src: place, .. } | Sse::Extract { dst: place, .. } => match place {
                Place::Mem(mem) => Some(mem),
                Place::Reg(_) => None,
            },
            Sse::MaskedStore { at: mem, .. } | Sse::SaveAll { mem, .. } | Sse::RestoreAll { mem, .. } | Sse::LoadControl(mem) | Sse::StoreControl(mem) | Sse::Flush(mem) => Some(mem),
            Sse::Shift { .. } | Sse::ShiftBytes { .. } | Sse::MoveMask { .. } | Sse::ExtractWord { .. } | Sse::Fence => None,
        }
    }
}
