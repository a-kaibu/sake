//! MMX の命令の持ち上げ: 読む相手 (メモリか 32 ビットのレジスタ) は他の作用と値で読み、MM レジスタの計算とメモリへの書き込みは
//! [`Effect::X87`] ([`crate::ir::Unit::Mmx`]。参照実行器の MMX の命令と同じ意味)。待つ命令がメモリを読むなら、x87 の命令と同じく
//! 読む前に [`Effect::X87Wait`] で待っている例外を確かめる。

use sake_cpu::ieee::Size;
use sake_cpu::inst::mmx::{Mm, MmCount, Mmx};
use sake_cpu::inst::sse::{Convert, Mix, Way, Xmm};
use sake_cpu::inst::{MemRef, Place};
use sake_cpu::{RegBits, Width};

use super::Exec;
use crate::ir::{Effect, Float, LiftedMmx, Span, Unit, Vector, X87Step};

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
/// - 後: MMX の作用が運ぶ命令 ([`carried`]) か、XMM の作用に分けて持ち上げる変換 ([`conversion`]) なら真 @test(support_matches_what_the_lifter_does)
#[must_use]
pub const fn lifted(op: Mmx) -> bool {
    carried(op) || conversion(op).is_some()
}

/// MMX の作用 ([`Unit::Mmx`]) が丸ごと運ぶ命令か。
///
/// # 契約
/// - 後: MASKMOVQ と XMM を読み書きする命令 (MOVQ2DQ・MOVDQ2Q・整数と浮動小数点の変換) の他なら真 @test(support_matches_what_the_lifter_does)
#[must_use]
pub(crate) const fn carried(op: Mmx) -> bool {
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

/// 整数と浮動小数点の変換のうち持ち上げる形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conversion {
    /// CVTPI2PS・CVTPI2PD xmm, m64 (MMX の状態に触れない)。
    FromInts { size: Size, dst: RegBits, mem: MemRef },
    /// CVTPS2PI・CVTTPS2PI mm, xmm/m64。
    ToInts { truncate: bool, dst: RegBits, src: Xmm },
}

/// 命令 `op` が持ち上げる変換なら、その形。
///
/// # 契約
/// - 拒む: 変換でない命令・MM レジスタから読む CVTPI2PS と CVTPI2PD・CVTPD2PI と CVTTPD2PI なら `None`
/// - 後: 命令の欄を移した形 @test(conversions_between_mmx_and_xmm_match_the_reference)
///
/// 篩型で絞らない: 欄を移すだけ
const fn conversion(op: Mmx) -> Option<Conversion> {
    match op {
        Mmx::FromInts { size, dst, src: Mm::Mem(mem) } => Some(Conversion::FromInts { size, dst, mem }),
        Mmx::ToInts { size: Size::Single, truncate, dst, src } => Some(Conversion::ToInts { truncate, dst, src }),
        Mmx::FromInts { src: Mm::Reg(_), .. }
        | Mmx::ToInts { size: Size::Double, .. }
        | Mmx::MoveToMm { .. }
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
        | Mmx::Empty => None,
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
        if let Some(conversion) = conversion(op) {
            self.mmx_conversion(conversion, at, len);
            return true;
        }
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

    /// 変換 `conversion` (番地 `at`、`len` バイト) を写す。
    ///
    /// # 契約
    /// - 後: FromInts は XMM の変換の作用 (単精度は上の 64 ビットを残す)。ToInts は待つ確かめ、二つの欄の変換の作用、MM レジスタへ置く MMX の作用を足す @test(conversions_between_mmx_and_xmm_match_the_reference) @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (命令を持ち上げるだけ)
    #[flux_rs::spec(fn(&mut Self, Conversion, u32, u8) -> ())]
    fn mmx_conversion(&mut self, conversion: Conversion, at: u32, len: u8) {
        match conversion {
            Conversion::FromInts { size: Size::Double, dst, mem } => self.convert(Convert::IntsToDoubles, dst, Xmm::Mem(mem)),
            // CVTDQ2PS と同じ変換の上の 2 つの欄は 0 の変換 (正確) なので、その欄を元の値に戻せば CVTPI2PS になる。
            Conversion::FromInts { size: Size::Single, dst, mem } => {
                let high = [self.xmm_load(dst, 2), self.xmm_load(dst, 3)];
                self.vector(Vector::Convert(Convert::IntsToSingles), dst, Xmm::Mem(mem), Span::Eight, false);
                self.xmm_write_from(dst, 2, &high);
            }
            Conversion::ToInts { truncate, dst, src } => {
                self.b.effect(Effect::X87Wait);
                let source = self.sse_source(src, Span::Eight, false);
                let values = [self.source_lane(source, 0), self.source_lane(source, 1)];
                let [low, high] = [false, true].map(|upper| self.b.yielding(Effect::Float(Float::ToIntPair { truncate, values, upper })));
                let zero = self.b.c(0);
                self.b.effect(Effect::X87(X87Step { op: Unit::Mmx(LiftedMmx::load(dst)), at, len, src: [low, high, zero], offset: zero, addr: zero, flags: zero }));
            }
        }
    }
}
