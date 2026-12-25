//! MMX の命令の持ち上げ: 読む相手 (メモリか 32 ビットのレジスタ) は他の作用と値で読み、MM レジスタの計算とメモリへの書き込みは
//! [`Effect::X87`] ([`crate::ir::Unit::Mmx`]。参照実行器の MMX の命令と同じ意味)。待つ命令がメモリを読むなら、x87 の命令と同じく
//! 読む前に [`Effect::X87Wait`] で待っている例外を確かめる。

use sake_cpu::Width;
use sake_cpu::inst::mmx::{Mm, MmCount, Mmx};
use sake_cpu::inst::sse::{Mix, Way};
use sake_cpu::inst::{MemRef, Place};

use super::Exec;
use crate::ir::{Effect, LiftedMmx, Unit, X87Step};

/// 命令が MM レジスタの他から読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// 読まない。
    None,
    /// 16・32 ビットのレジスタかメモリ (MOVD・PINSRW)。
    Place(Width, Place),
    /// 64 ビットのメモリ。
    Quad(MemRef),
}

/// 持ち上げる MMX の命令か ([`crate::support::support`] と [`Exec::mmx`] が同じ表を使う)。
///
/// # 契約
/// - 後: MASKMOVQ と XMM を読み書きする命令 (MOVQ2DQ・MOVDQ2Q・整数と浮動小数点の変換) の他なら真 @test(support_matches_what_the_lifter_does)
#[must_use]
pub const fn lifted(op: Mmx) -> bool {
    match op {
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
        | Mmx::Empty => true,
        Mmx::MaskedStore { .. } | Mmx::ToXmm { .. } | Mmx::FromXmm { .. } | Mmx::FromInts { .. } | Mmx::ToInts { .. } => false,
    }
}

/// 命令 `op` が MM レジスタの他から読む値。
///
/// # 契約
/// - 後: MOVD mm は 32 ビット、PINSRW は 16 ビットのレジスタかメモリ、PUNPCKL は 32 ビットのメモリ、他の読む側がメモリの命令は 64 ビットのメモリ、他は None @test(mmx_blocks_match_the_reference) @test(a_low_unpack_reads_four_bytes)
const fn source_of(op: Mmx) -> Source {
    match op {
        Mmx::MoveToMm { src, .. } => Source::Place(Width::W32, src),
        Mmx::InsertWord { src, .. } => Source::Place(Width::W16, src),
        Mmx::Mix { op: Mix::UnpackLow(_), src: Mm::Mem(mem), .. } => Source::Place(Width::W32, Place::Mem(mem)),
        Mmx::Move { way: Way::Load, other: Mm::Mem(mem), .. }
        | Mmx::Int { src: Mm::Mem(mem), .. }
        | Mmx::Bits { src: Mm::Mem(mem), .. }
        | Mmx::Mix { src: Mm::Mem(mem), .. }
        | Mmx::Shift { count: MmCount::Mm(Mm::Mem(mem)), .. }
        | Mmx::Shuffle { src: Mm::Mem(mem), .. } => Source::Quad(mem),
        Mmx::MoveFromMm { .. }
        | Mmx::Move { .. }
        | Mmx::Int { .. }
        | Mmx::Bits { .. }
        | Mmx::Mix { .. }
        | Mmx::Shift { .. }
        | Mmx::Shuffle { .. }
        | Mmx::MoveMask { .. }
        | Mmx::ExtractWord { .. }
        | Mmx::MaskedStore { .. }
        | Mmx::ToXmm { .. }
        | Mmx::FromXmm { .. }
        | Mmx::FromInts { .. }
        | Mmx::ToInts { .. }
        | Mmx::Empty => Source::None,
    }
}

impl Exec<'_> {
    /// MMX の命令 `op` (番地 `at`、`len` バイト) を写す。持ち上げない命令なら何も足さずに偽。
    ///
    /// # 契約
    /// - 後: 持ち上げる命令なら、(メモリを読むなら待つ確かめと) 読み出しの作用、計算 (書く命令は書く番地つき) の作用を足し、32 ビットのレジスタへ書く命令ならその値を入れて真。持ち上げない命令なら何も足さずに偽 @test(mmx_blocks_match_the_reference)
    /// - 変える: self.b, self.next
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (命令を持ち上げるだけ)
    #[flux_rs::spec(fn(&mut Self, Mmx, u32, u8) -> bool)]
    pub(super) fn mmx(&mut self, op: Mmx, at: u32, len: u8) -> bool {
        let Some(lifted) = LiftedMmx::new(op) else {
            return false;
        };
        let zero = self.b.c(0);
        let src = match source_of(op) {
            Source::None => [zero, zero],
            Source::Place(width, place) => {
                if matches!(place, Place::Mem(_)) {
                    self.b.effect(Effect::X87Wait);
                }
                [self.read(width, place), zero]
            }
            Source::Quad(mem) => {
                self.b.effect(Effect::X87Wait);
                let addr = self.address(self.old, mem);
                self.quad(addr)
            }
        };
        let addr = match op {
            Mmx::MoveFromMm { dst: Place::Mem(mem), .. } | Mmx::Move { way: Way::Store, other: Mm::Mem(mem), .. } => self.address(self.old, mem),
            Mmx::MoveFromMm { .. }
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
            | Mmx::Empty => zero,
        };
        let [low, high] = src;
        let step = Effect::X87(X87Step { op: Unit::Mmx(lifted), at, len, src: [low, high, zero], offset: zero, addr, flags: zero });
        match lifted.target() {
            Some(target) => {
                let value = self.b.yielding(step);
                self.set_part(target, value);
            }
            None => {
                self.b.effect(step);
            }
        }
        true
    }
}
