//! 持ち上げる MMX の命令 ([`LiftedMmx`]) と、その命令が MM レジスタ・32 ビットのレジスタ・メモリに施すこと。

use sake_cpu::inst::Place;
use sake_cpu::inst::mmx::{Mm, MmCount, Mmx};
use sake_cpu::inst::sse::{Bits, Int, Way};
use sake_cpu::{RegBits, RegRef};

/// 持ち上げる MMX の命令 ([`crate::lift::mmx_lifted`] が真の命令だけ)。作るのは [`LiftedMmx::new`] だけなので、
/// MMX の作用を受け取る側 (最適化の段) は持ち上げない命令を確かめなくてよい。
///
/// ```compile_fail
/// // 持ち上げない命令 (MASKMOVQ など) を、確かめずに包むことはできない。
/// let _ = sake_ssa::ir::LiftedMmx(sake_cpu::inst::mmx::Mmx::Empty);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiftedMmx(Mmx);

/// MM レジスタ `i` のビット。
///
/// # 契約
/// - 後: 1 << (i の下位 3 ビット)
///
/// 篩型で絞らない: 番号は下位 3 ビットだけを使うので全ての値を受け付ける
#[flux_rs::spec(fn(RegBits) -> u8)]
const fn bit(i: RegBits) -> u8 {
    1u8 << (i & 7)
}

/// 相手 `mm` が MM レジスタならそのビット。
///
/// # 契約
/// - 後: MM レジスタならそのビット、メモリなら 0
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(Mm) -> u8)]
const fn mm(mm: Mm) -> u8 {
    match mm {
        Mm::Reg(reg) => bit(reg),
        Mm::Mem(_) => 0,
    }
}

/// 二つの相手 `dst` と `src` の値による MM レジスタのビット。`cancels` なら、同じレジスタどうしの結果は値によらない。
///
/// # 契約
/// - 後: 二つの相手のビット (cancels で同じ MM レジスタなら 0)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(RegBits, Mm, bool) -> u8)]
const fn operands(dst: RegBits, src: Mm, cancels: bool) -> u8 {
    if cancels && mm(src) == bit(dst) { 0 } else { bit(dst) | mm(src) }
}

impl LiftedMmx {
    /// 持ち上げる命令 `op` を包む。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 (`lift::mmx_lifted` が偽) なら `None`
    /// - 後: `op` を包んだもの @test(support_matches_what_the_lifter_does)
    #[must_use]
    pub const fn new(op: Mmx) -> Option<LiftedMmx> {
        if crate::lift::mmx_lifted(op) { Some(LiftedMmx(op)) } else { None }
    }

    /// 包んだ命令。
    ///
    /// # 契約
    /// - 後: new に渡した命令 @test(mmx_registers_match_the_reference)
    #[must_use]
    pub const fn get(self) -> Mmx {
        self.0
    }

    /// 結果が値による MM レジスタのビット (同じレジスタどうしの PXOR・PANDN・PSUB・PSUBS・PSUBUS・PCMPEQ・PCMPGT は値によらないので読まない)。
    ///
    /// # 契約
    /// - 後: 参照実行器が命令を行った結果 (MM レジスタ・レジスタ・メモリ) は、このビットの無い MM レジスタの値を変えても同じ @test(mmx_registers_match_the_reference)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8)]
    pub const fn reads(self) -> u8 {
        match self.0 {
            Mmx::Int { op, dst, src, .. } => operands(dst, src, matches!(op, Int::Sub | Int::SubSigned | Int::SubUnsigned | Int::Equal | Int::Greater)),
            Mmx::Bits { op, dst, src } => operands(dst, src, matches!(op, Bits::Xor | Bits::AndNot)),
            Mmx::Mix { dst, src, .. } => operands(dst, src, false),
            Mmx::Shift { dst, count: MmCount::Mm(count), .. } => bit(dst) | mm(count),
            Mmx::Shift { dst, count: MmCount::Imm(_), .. } | Mmx::InsertWord { dst, .. } => bit(dst),
            Mmx::Move { way: Way::Load, other: src, .. } | Mmx::Shuffle { src, .. } | Mmx::FromInts { src, .. } => mm(src),
            Mmx::Move { way: Way::Store, mm: src, .. } | Mmx::MoveFromMm { mm: src, .. } | Mmx::MoveMask { src, .. } | Mmx::ExtractWord { src, .. } | Mmx::ToXmm { mm: src, .. } => bit(src),
            Mmx::MaskedStore { src, mask, .. } => bit(src) | bit(mask),
            Mmx::MoveToMm { .. } | Mmx::FromXmm { .. } | Mmx::ToInts { .. } | Mmx::Empty => 0,
        }
    }

    /// 書く MM レジスタ (メモリ・32 ビットのレジスタへ書く命令と EMMS は `None`)。
    ///
    /// # 契約
    /// - 拒む: MM レジスタへ書かない命令なら `None`
    /// - 後: 参照実行器が書く MM レジスタの番号 (0 から 7) @test(mmx_registers_match_the_reference)
    ///
    /// 篩型で絞らない: 番号は命令の欄をそのまま返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<RegBits>)]
    pub const fn writes(self) -> Option<RegBits> {
        match self.0 {
            Mmx::MoveToMm { mm: dst, .. }
            | Mmx::Move { way: Way::Load, mm: dst, .. }
            | Mmx::Move { way: Way::Store, other: Mm::Reg(dst), .. }
            | Mmx::Int { dst, .. }
            | Mmx::Bits { dst, .. }
            | Mmx::Mix { dst, .. }
            | Mmx::Shift { dst, .. }
            | Mmx::Shuffle { dst, .. }
            | Mmx::InsertWord { dst, .. }
            | Mmx::FromXmm { mm: dst, .. }
            | Mmx::ToInts { dst, .. } => Some(dst & 7),
            Mmx::Move { way: Way::Store, other: Mm::Mem(_), .. }
            | Mmx::MoveFromMm { .. }
            | Mmx::MoveMask { .. }
            | Mmx::ExtractWord { .. }
            | Mmx::MaskedStore { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromInts { .. }
            | Mmx::Empty => None,
        }
    }

    /// メモリへ書く命令 (MOVD・MOVQ・MOVNTQ) の書くビット数。
    ///
    /// # 契約
    /// - 拒む: メモリへ書かない命令なら `None`
    /// - 後: MOVD m32 は 32、MOVQ m64・MOVNTQ は 64 @test(mmx_blocks_match_the_reference)
    ///
    /// 篩型で絞らない: ビット数は形ごとの定数
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub const fn stored_bits(self) -> Option<u32> {
        match self.0 {
            Mmx::MoveFromMm { dst: Place::Mem(_), .. } => Some(32),
            Mmx::Move { way: Way::Store, other: Mm::Mem(_), .. } => Some(64),
            // 書かない命令と、持ち上げない MASKMOVQ (LiftedMmx が包まない)。
            Mmx::MoveFromMm { dst: Place::Reg(_), .. }
            | Mmx::Move { .. }
            | Mmx::MoveToMm { .. }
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
            | Mmx::FromInts { .. }
            | Mmx::ToInts { .. }
            | Mmx::Empty => None,
        }
    }

    /// 値を受け取る 32 ビットのレジスタ (MOVD r32・PMOVMSKB・PEXTRW)。作用はその値を返す。
    ///
    /// # 契約
    /// - 拒む: レジスタへ書かない命令なら `None`
    /// - 後: 参照実行器が書くレジスタ @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn target(self) -> Option<RegRef> {
        match self.0 {
            Mmx::MoveFromMm { dst: Place::Reg(dst), .. } | Mmx::MoveMask { dst, .. } | Mmx::ExtractWord { dst, .. } => Some(dst),
            Mmx::MoveFromMm { dst: Place::Mem(_), .. }
            | Mmx::MoveToMm { .. }
            | Mmx::Move { .. }
            | Mmx::Int { .. }
            | Mmx::Bits { .. }
            | Mmx::Mix { .. }
            | Mmx::Shift { .. }
            | Mmx::Shuffle { .. }
            | Mmx::InsertWord { .. }
            | Mmx::MaskedStore { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromXmm { .. }
            | Mmx::FromInts { .. }
            | Mmx::ToInts { .. }
            | Mmx::Empty => None,
        }
    }
}
