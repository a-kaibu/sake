//! MMX の命令の持ち上げ: 命令ごとに一つの作用 ([`Effect::Mmx`]。待っている例外の確かめ・メモリの読み書き・計算を含む)。
//!
//! 持ち上げるのは、MM レジスタとメモリと汎用レジスタだけに触れる命令の全てと EMMS。XMM に触れる変換と移動
//! (CVTPI2PS・CVTPS2PI・MOVQ2DQ・MOVDQ2Q など) と、バイトごとに書くかを選ぶ MASKMOVQ は参照実行器が実行する。

use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::sse::{Int, Lane, Mix, Shift};

use super::Exec;
use crate::ir::{Effect, LiftedMmx, MmxStep};

/// 解読が作る、欄ごとの整数の演算と欄の幅の組か。
///
/// # 契約
/// - 後: PADD・PSUB は全ての幅、飽和の足し算・引き算は 8・16 ビット、比べる命令は 8・16・32 ビット、PMULLW・PMULHW・PMULHUW・PMINSW・PMAXSW は 16 ビット、PAVG は 8・16 ビット、PMINUB・PMAXUB は 8 ビットなら真 @test(every_lifted_mmx_form_is_decoded)
const fn int_lifted(op: Int, lane: Lane) -> bool {
    match op {
        Int::Add | Int::Sub => true,
        Int::AddSigned | Int::AddUnsigned | Int::SubSigned | Int::SubUnsigned | Int::Average => matches!(lane, Lane::B | Lane::W),
        Int::Equal | Int::Greater => matches!(lane, Lane::B | Lane::W | Lane::D),
        Int::MulLow | Int::MulHigh | Int::MulHighUnsigned | Int::MinSigned | Int::MaxSigned => matches!(lane, Lane::W),
        Int::MinUnsigned | Int::MaxUnsigned => matches!(lane, Lane::B),
    }
}

/// 持ち上げる MMX の命令か ([`crate::support::support`] と [`Exec::mmx`] が同じ表を使う)。
///
/// # 契約
/// - 後: MOVD・MOVQ・MOVNTQ・欄ごとの整数の演算・ビットの演算・PUNPCK・PACK・PMULUDQ・PMADDWD・PSADBW・シフト・PSHUFW・PMOVMSKB・PEXTRW・PINSRW・EMMS なら真、XMM に触れる命令と MASKMOVQ なら偽 @test(support_matches_what_the_lifter_does) @test(every_lifted_mmx_form_is_decoded)
#[must_use]
pub const fn lifted(op: Mmx) -> bool {
    match op {
        Mmx::MoveToMm { .. }
        | Mmx::MoveFromMm { .. }
        | Mmx::Move { .. }
        | Mmx::Bits { .. }
        | Mmx::Shuffle { .. }
        | Mmx::MoveMask { .. }
        | Mmx::ExtractWord { .. }
        | Mmx::InsertWord { .. }
        | Mmx::Empty => true,
        Mmx::Int { op, lane, .. } => int_lifted(op, lane),
        Mmx::Mix { op, .. } => match op {
            Mix::UnpackLow(lane) | Mix::UnpackHigh(lane) => !matches!(lane, Lane::Q),
            Mix::PackSigned(lane) => matches!(lane, Lane::W | Lane::D),
            Mix::PackUnsigned | Mix::MulWide | Mix::MulAdd | Mix::SumAbsDiff => true,
        },
        Mmx::Shift { op, lane, .. } => match (op, lane) {
            (Shift::Left | Shift::Right, Lane::W | Lane::D | Lane::Q) | (Shift::Arithmetic, Lane::W | Lane::D) => true,
            (Shift::Left | Shift::Right, Lane::B) | (Shift::Arithmetic, Lane::B | Lane::Q) => false,
        },
        Mmx::MaskedStore { .. } | Mmx::ToXmm { .. } | Mmx::FromXmm { .. } | Mmx::FromInts { .. } | Mmx::ToInts { .. } => false,
    }
}

impl Exec<'_> {
    /// MMX の命令 `op` (番地 `at`、`len` バイト) を写す。持ち上げない命令なら何も足さずに偽。
    ///
    /// # 契約
    /// - 後: 持ち上げる命令なら、番地と読む汎用レジスタの値を持つ一つの作用を足し、汎用レジスタへ書く命令ならその値をレジスタへ入れて真。持ち上げない命令なら何も足さずに偽 @test(mmx_blocks_match_the_reference)
    /// - 変える: self.b, self.next
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (命令を持ち上げるだけ)
    #[flux_rs::spec(fn(&mut Self, Mmx, u32, u8) -> bool)]
    pub(super) fn mmx(&mut self, op: Mmx, at: u32, len: u8) -> bool {
        let Some(lifted) = LiftedMmx::new(op) else {
            return false;
        };
        let addr = match op.memory() {
            Some((mem, _, _)) => self.address(self.old, mem),
            None => self.b.c(0),
        };
        let value = match lifted.source() {
            Some(reg) => self.old.get(reg),
            None => self.b.c(0),
        };
        let step = MmxStep { op: lifted, at, len, addr, value };
        match lifted.target() {
            Some(target) => {
                let value = self.b.yielding(Effect::Mmx(step));
                self.set_part(target, value);
            }
            None => {
                self.b.effect(Effect::Mmx(step));
            }
        }
        true
    }
}
