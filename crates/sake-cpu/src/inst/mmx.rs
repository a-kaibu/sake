//! MMX の命令と、SSE・SSE2 が MMX のレジスタに足した命令の意味定義。
//!
//! MMX のレジスタ MM0 から MM7 は x87 の物理的なレジスタ R0 から R7 の仮数 (下位 64 ビット) に重なる
//! (ST(i) でなく物理的な番号。Intel SDM 9.5)。EMMS の他の命令は、命令を始める前に待っている隠していない
//! x87 の例外があれば #MF で止まり、完了すると x87 の TOP を 0、全てのレジスタを空きでなくする。MM レジスタを
//! 書くと、重なる x87 のレジスタの符号と指数 (ビット 64 から 79) が全て 1 になる。EMMS は全てのレジスタを空きにする。
//!
//! 欄ごとの演算の種類 ([`Int`]・[`Mix`]・[`Shift`]・[`Bits`]) は XMM の形 ([`crate::inst::sse`]) と同じものを
//! 使い、意味も同じ関数で計算する (幅が 64 ビットになるだけ)。

use crate::ieee::Size;
use crate::inst::sse::{Bits, Int, Lane, Mix, Shift, Way, Xmm};
use crate::inst::{MemRef, Place};
use crate::state::{RegBits, RegRef};

/// MM レジスタかメモリのオペランド (ModRM の r/m の側)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mm {
    /// MM0 から MM7。
    Reg(RegBits),
    /// メモリ (64 ビット)。
    Mem(MemRef),
}

/// シフトの量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MmCount {
    /// 即値。
    Imm(u8),
    /// MM レジスタかメモリの 64 ビット。
    Mm(Mm),
}

/// MMX の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mmx {
    /// MOVD mm, r/m32 (上の 32 ビットを 0)。
    MoveToMm {
        /// 書く MM。
        mm: RegBits,
        /// 読む 32 ビットのレジスタかメモリ。
        src: Place,
    },
    /// MOVD r/m32, mm (下の 32 ビット)。
    MoveFromMm {
        /// 書く 32 ビットのレジスタかメモリ。
        dst: Place,
        /// 読む MM。
        mm: RegBits,
    },
    /// MOVQ mm, mm/m64・MOVQ mm/m64, mm・MOVNTQ m64, mm (64 ビット)。
    Move {
        /// 向き (`mm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の MM。
        mm: RegBits,
        /// ModRM の r/m (MM かメモリ)。
        other: Mm,
    },
    /// 欄ごとの整数の演算 (PADD・PSUB・PCMP・PMUL・PAVG・PMIN・PMAX など)。
    Int {
        /// 演算。
        op: Int,
        /// 欄の幅。
        lane: Lane,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Mm,
    },
    /// ビットの演算 (PAND・PANDN・POR・PXOR、64 ビット全て)。
    Bits {
        /// 演算。
        op: Bits,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Mm,
    },
    /// 欄を並べ替える・混ぜる・詰める演算 (PUNPCK・PACK・PMULUDQ・PMADDWD・PSADBW)。
    Mix {
        /// 演算。
        op: Mix,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Mm,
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
        count: MmCount,
    },
    /// PSHUFW: 二つ目の 16 ビットの欄 4 つを即値で選ぶ。
    Shuffle {
        /// 即値。
        order: u8,
        /// 結果。
        dst: RegBits,
        /// 選ぶ元。
        src: Mm,
    },
    /// PMOVMSKB r32, mm: バイトの最上位のビット 8 つを集めて 32 ビットのレジスタへ (上は 0)。
    MoveMask {
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む MM。
        src: RegBits,
    },
    /// PEXTRW r32, mm, imm8: 16 ビットの欄 (即値の下位 2 ビット) を 32 ビットのレジスタへ (上は 0)。
    ExtractWord {
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む MM。
        src: RegBits,
        /// 欄。
        index: u8,
    },
    /// PINSRW mm, r32/m16, imm8: 32 ビットのレジスタの下位 16 ビットかメモリの 16 ビットを欄 (即値の下位 2 ビット) へ。
    InsertWord {
        /// 書く MM。
        dst: RegBits,
        /// 読むレジスタかメモリ。
        src: Place,
        /// 欄。
        index: u8,
    },
    /// MASKMOVQ: 二つ目のバイトの最上位のビットが立つバイトだけ、一つ目のバイトを DS:EDI (セグメントの上書きと
    /// 番地の幅に従う) へ書く。
    MaskedStore {
        /// 書くバイト。
        src: RegBits,
        /// 選ぶ印。
        mask: RegBits,
        /// 書く先 (基底 EDI のメモリのオペランド)。
        at: MemRef,
    },
    /// MOVQ2DQ xmm, mm: MM を XMM の下の 64 ビットへ (上を 0)。
    ToXmm {
        /// 書く XMM。
        xmm: RegBits,
        /// 読む MM。
        mm: RegBits,
    },
    /// MOVDQ2Q mm, xmm: XMM の下の 64 ビットを MM へ。
    FromXmm {
        /// 書く MM。
        mm: RegBits,
        /// 読む XMM。
        xmm: RegBits,
    },
    /// CVTPI2PS (単精度: XMM の下の 2 つの欄へ、上の 64 ビットはそのまま)・CVTPI2PD (倍精度: XMM の 2 つの欄へ):
    /// 32 ビットの整数 2 つから。読む元がメモリなら SSE の命令として動き、x87 の状態に触れない。
    FromInts {
        /// 結果の大きさ。
        size: Size,
        /// 書く XMM。
        dst: RegBits,
        /// 読む MM かメモリ (64 ビット)。
        src: Mm,
    },
    /// CVTPS2PI・CVTTPS2PI (単精度: XMM かメモリの 64 ビットの 2 つ)・CVTPD2PI・CVTTPD2PI (倍精度: XMM か 16 に揃った
    /// メモリの 128 ビット): 32 ビットの整数 2 つを MM へ (`truncate` なら 0 の方向)。
    ToInts {
        /// 読む値の大きさ。
        size: Size,
        /// 0 の方向へ切り捨てる (CVTT)。
        truncate: bool,
        /// 書く MM。
        dst: RegBits,
        /// 読む XMM かメモリ。
        src: Xmm,
    },
    /// EMMS: x87 の全てのレジスタを空きにする。
    Empty,
}

impl Mmx {
    /// MMX の状態に移る命令か (EMMS と、メモリから読む CVTPI2PS・CVTPI2PD の他の全て)。移る命令は、待っている
    /// 隠していない x87 の例外があれば #MF で止まり、完了すると TOP を 0、全てのレジスタを空きでなくする。
    ///
    /// # 契約
    /// - 後: EMMS とメモリの形の CVTPI2PS・CVTPI2PD なら `false`、他は `true` @test(mmx_instructions_enter_the_mmx_state)
    #[must_use]
    pub const fn enters(self) -> bool {
        match self {
            Mmx::Empty | Mmx::FromInts { src: Mm::Mem(_), .. } => false,
            Mmx::MoveToMm { .. }
            | Mmx::MoveFromMm { .. }
            | Mmx::Move { .. }
            | Mmx::Int { .. }
            | Mmx::Bits { .. }
            | Mmx::Mix { .. }
            | Mmx::Shift { .. }
            | Mmx::Shuffle { .. }
            | Mmx::MoveMask { .. }
            | Mmx::ExtractWord { .. }
            | Mmx::InsertWord { .. }
            | Mmx::MaskedStore { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromXmm { .. }
            | Mmx::FromInts { src: Mm::Reg(_), .. }
            | Mmx::ToInts { .. } => true,
        }
    }

    /// 待っている隠していない x87 の例外を #MF として調べる命令か (EMMS と、MMX の状態に移る命令)。
    ///
    /// # 契約
    /// - 後: メモリの形の CVTPI2PS・CVTPI2PD の他は `true` @test(mmx_instructions_enter_the_mmx_state)
    #[must_use]
    pub const fn waits(self) -> bool {
        matches!(self, Mmx::Empty) || self.enters()
    }

    /// メモリの相手の番地の式と、向き (読むか書くか) と、バイト数。
    ///
    /// # 契約
    /// - 拒む: メモリの相手が無ければ `None`
    /// - 後: MOVD は 4 バイト、PINSRW は 2 バイト、倍精度の CVT(T)PD2PI は 16 バイト、他は 8 バイト。MOVD r/m32, mm・MOVQ mm/m64, mm・MOVNTQ・MASKMOVQ は書き、他は読む @test(mmx_blocks_match_the_reference)
    ///
    /// 篩型で絞らない: バイト数は形ごとの定数
    #[must_use]
    #[flux_rs::spec(fn(Mmx) -> Option<(MemRef, Way, u32)>)]
    pub const fn memory(self) -> Option<(MemRef, Way, u32)> {
        match self {
            Mmx::MoveToMm { src: Place::Mem(mem), .. } => Some((mem, Way::Load, 4)),
            Mmx::MoveFromMm { dst: Place::Mem(mem), .. } => Some((mem, Way::Store, 4)),
            Mmx::Move { way, other: Mm::Mem(mem), .. } => Some((mem, way, 8)),
            Mmx::InsertWord { src: Place::Mem(mem), .. } => Some((mem, Way::Load, 2)),
            Mmx::Int { src: Mm::Mem(mem), .. }
            | Mmx::Bits { src: Mm::Mem(mem), .. }
            | Mmx::Mix { src: Mm::Mem(mem), .. }
            | Mmx::Shift { count: MmCount::Mm(Mm::Mem(mem)), .. }
            | Mmx::Shuffle { src: Mm::Mem(mem), .. }
            | Mmx::FromInts { src: Mm::Mem(mem), .. }
            | Mmx::ToInts { size: Size::Single, src: Xmm::Mem(mem), .. } => Some((mem, Way::Load, 8)),
            Mmx::ToInts { size: Size::Double, src: Xmm::Mem(mem), .. } => Some((mem, Way::Load, 16)),
            Mmx::MaskedStore { at, .. } => Some((at, Way::Store, 8)),
            Mmx::MoveToMm { src: Place::Reg(_), .. }
            | Mmx::MoveFromMm { dst: Place::Reg(_), .. }
            | Mmx::Move { other: Mm::Reg(_), .. }
            | Mmx::InsertWord { src: Place::Reg(_), .. }
            | Mmx::Int { src: Mm::Reg(_), .. }
            | Mmx::Bits { src: Mm::Reg(_), .. }
            | Mmx::Mix { src: Mm::Reg(_), .. }
            | Mmx::Shift { count: MmCount::Imm(_) | MmCount::Mm(Mm::Reg(_)), .. }
            | Mmx::Shuffle { src: Mm::Reg(_), .. }
            | Mmx::FromInts { src: Mm::Reg(_), .. }
            | Mmx::ToInts { src: Xmm::Reg(_), .. }
            | Mmx::MoveMask { .. }
            | Mmx::ExtractWord { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromXmm { .. }
            | Mmx::Empty => None,
        }
    }

    /// メモリの相手を番地 `addr` そのもの ([`MemRef::absolute`]) にした命令。Guest SSA は番地を値として持ち、ブロックの
    /// 実行 (sake-ssa の eval) はこの命令を参照実行器で行う。
    ///
    /// # 契約
    /// - 後: メモリの相手の番地だけを `addr` にした同じ命令 (メモリの相手が無ければそのまま) @test(mmx_blocks_match_the_reference)
    ///
    /// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
    #[must_use]
    #[flux_rs::spec(fn(Mmx, u32) -> Mmx)]
    pub const fn at_address(self, addr: u32) -> Mmx {
        let at = MemRef::absolute(addr);
        match self {
            Mmx::MoveToMm { mm, src } => Mmx::MoveToMm { mm, src: src.at_address(addr) },
            Mmx::MoveFromMm { dst, mm } => Mmx::MoveFromMm { dst: dst.at_address(addr), mm },
            Mmx::Move { way, mm, other } => Mmx::Move { way, mm, other: other.at_address(addr) },
            Mmx::Int { op, lane, dst, src } => Mmx::Int { op, lane, dst, src: src.at_address(addr) },
            Mmx::Bits { op, dst, src } => Mmx::Bits { op, dst, src: src.at_address(addr) },
            Mmx::Mix { op, dst, src } => Mmx::Mix { op, dst, src: src.at_address(addr) },
            Mmx::Shift { op, lane, dst, count: MmCount::Mm(src) } => Mmx::Shift { op, lane, dst, count: MmCount::Mm(src.at_address(addr)) },
            Mmx::Shuffle { order, dst, src } => Mmx::Shuffle { order, dst, src: src.at_address(addr) },
            Mmx::InsertWord { dst, src, index } => Mmx::InsertWord { dst, src: src.at_address(addr), index },
            Mmx::MaskedStore { src, mask, at: _ } => Mmx::MaskedStore { src, mask, at },
            Mmx::FromInts { size, dst, src } => Mmx::FromInts { size, dst, src: src.at_address(addr) },
            Mmx::ToInts { size, truncate, dst, src: Xmm::Mem(_) } => Mmx::ToInts { size, truncate, dst, src: Xmm::Mem(at) },
            Mmx::Shift { count: MmCount::Imm(_), .. }
            | Mmx::ToInts { src: Xmm::Reg(_), .. }
            | Mmx::MoveMask { .. }
            | Mmx::ExtractWord { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromXmm { .. }
            | Mmx::Empty => self,
        }
    }
}

impl Mm {
    /// メモリの相手を番地 `addr` そのものにした相手 (レジスタはそのまま)。
    ///
    /// # 契約
    /// - 後: メモリなら番地が `addr` のメモリ、MM レジスタならそのまま @test(mmx_blocks_match_the_reference)
    ///
    /// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
    #[flux_rs::spec(fn(Mm, u32) -> Mm)]
    const fn at_address(self, addr: u32) -> Mm {
        match self {
            Mm::Reg(reg) => Mm::Reg(reg),
            Mm::Mem(_) => Mm::Mem(MemRef::absolute(addr)),
        }
    }
}
