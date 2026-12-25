//! 半分の幅の小数との変換。命令の無い 4 の対象では、整数の命令で計算する。

use crate::lower::build::Builder;
use crate::lower::code::{Cell, Op};

/// 1つの値を全部の成分で読む引数。
///
/// # 契約
/// - 後: 1つの値を全部の成分で読む引数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(u32) -> [Cell; 1])]
const fn all(value: u32) -> [Cell; 1] {
    [Cell::word(value)]
}

/// 符号を変えた整数。
///
/// # 契約
/// - 後: 符号を変えた整数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
fn minus(cells: &[Cell]) -> Vec<Cell> {
    cells.iter().map(|cell| cell.minus()).collect()
}

/// 半分の幅の小数の、指数の 5 ビット。
const EXPONENT: u32 = 31 << 10;

impl Builder {
    /// `f16tof32`
    ///
    /// # 契約
    /// - 後: 半分の幅の小数のビットから、単精度の小数を作る命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn widened(&mut self, own: &[Cell]) -> Vec<Cell> {
        if self.is_modern() {
            return self.each(Op::F16TOF32, &[own]);
        }
        let low = self.each(Op::AND, &[own, &all(0x3ff)]);
        let upper = self.direct(Op::USHR, &[&low, &all(8)]);
        let mut rest = self.each(Op::MOVC, &[&upper, &upper, &low]);
        let part = self.each(Op::USHR, &[&rest, &all(4)]);
        rest = self.each(Op::MOVC, &[&part, &part, &rest]);
        let least = self.each(Op::MOVC, &[&upper, &all(8), &all(0)]);
        let most = self.each(Op::MOVC, &[&upper, &all(12), &all(4)]);
        let mut high = self.each(Op::MOVC, &[&part, &most, &least]);
        for by in [2, 1] {
            let part = self.direct(Op::USHR, &[&rest, &all(by)]);
            let more = self.direct(Op::IADD, &[&high, &all(by)]);
            rest = self.each(Op::MOVC, &[&part, &part, &rest]);
            high = self.each(Op::MOVC, &[&part, &more, &high]);
        }
        let shift = self.each(Op::IADD, &[&minus(&high), &all(10)]);
        let shift = self.each(Op::MOVC, &[&low, &shift, &all(11)]);
        let moved = self.each(Op::ISHL, &[&low, &shift]);
        let power = self.each(Op::ISHL, &[&shift, &all(23)]);
        let power = self.each(Op::IADD, &[&minus(&power), &all(0x3880_0000)]);
        let moved = self.each(Op::ISHL, &[&moved, &all(13)]);
        let moved = self.each(Op::AND, &[&moved, &all(0x007f_e000)]);
        let small = self.each(Op::IADD, &[&power, &moved]);
        let small = self.each(Op::MOVC, &[&low, &small, &all(0)]);
        let power = self.each(Op::USHR, &[own, &all(10)]);
        let power = self.each(Op::ISHL, &[&power, &all(23)]);
        let power = self.each(Op::AND, &[&power, &all(0x0f80_0000)]);
        let power = self.each(Op::IADD, &[&power, &all(0x3800_0000)]);
        let part = self.each(Op::ISHL, &[own, &all(13)]);
        let part = self.each(Op::AND, &[&part, &all(0x007f_e000)]);
        let usual = self.direct(Op::IADD, &[&power, &part]);
        let huge = self.each(Op::IADD, &[&part, &all(0x7f80_0000)]);
        let head = self.each(Op::AND, &[own, &all(EXPONENT)]);
        let top = self.each(Op::IEQ, &[&head, &all(EXPONENT)]);
        let usual = self.each(Op::MOVC, &[&top, &huge, &usual]);
        let made = self.each(Op::MOVC, &[&head, &usual, &small]);
        let made = self.each(Op::AND, &[&made, &all(0x7fff_e000)]);
        let sign = self.each(Op::ISHL, &[own, &all(16)]);
        let sign = self.each(Op::AND, &[&sign, &all(0x8000_0000)]);
        self.each(Op::IADD, &[&made, &sign])
    }

    /// `f32tof16`
    ///
    /// # 契約
    /// - 後: 単精度の小数から、半分の幅の小数のビットを作る命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn narrowed(&mut self, own: &[Cell]) -> Vec<Cell> {
        if self.is_modern() {
            return self.each(Op::F32TOF16, &[own]);
        }
        let own = &self.bits(own);
        let power = self.each(Op::USHR, &[own, &all(23)]);
        let power = self.each(Op::AND, &[&power, &all(255)]);
        let shift = self.each(Op::IADD, &[&minus(&power), &all(113)]);
        let near = self.each(Op::ILT, &[&shift, &all(24)]);
        let part = self.each(Op::AND, &[own, &all(0x007f_ffff)]);
        let whole = self.each(Op::IADD, &[&part, &all(0x0080_0000)]);
        let small = self.each(Op::USHR, &[&whole, &shift]);
        let small = self.each(Op::AND, &[&near, &small]);
        let small = self.each(Op::USHR, &[&small, &all(13)]);
        let size = self.each(Op::AND, &[own, &all(0x7fff_ffff)]);
        let usual = self.each(Op::IADD, &[&size, &all(0xc800_0000)]);
        let usual = self.each(Op::USHR, &[&usual, &all(13)]);
        let low = self.each(Op::ULT, &[&size, &all(0x3880_0000)]);
        let made = self.each(Op::MOVC, &[&low, &small, &usual]);
        let beyond = self.each(Op::ULT, &[&all(0x47ff_e000), &size]);
        let made = self.each(Op::MOVC, &[&beyond, &all(0x7bff), &made]);
        let (first, second) = (self.each(Op::USHR, &[own, &all(13)]), self.each(Op::USHR, &[own, &all(3)]));
        let kept = self.each(Op::OR, &[&first, &second]);
        let kept = self.each(Op::OR, &[&kept, own]);
        let kept = self.each(Op::AND, &[&kept, &all(1023)]);
        let kept = self.each(Op::IADD, &[&kept, &all(EXPONENT)]);
        let kept = self.each(Op::MOVC, &[&part, &kept, &all(EXPONENT)]);
        let head = self.each(Op::AND, &[own, &all(0x7f80_0000)]);
        let top = self.each(Op::IEQ, &[&head, &all(0x7f80_0000)]);
        let made = self.each(Op::MOVC, &[&top, &kept, &made]);
        let made = self.each(Op::AND, &[&made, &all(0x7fff)]);
        let sign = self.each(Op::USHR, &[own, &all(16)]);
        let sign = self.each(Op::AND, &[&sign, &all(0x8000)]);
        self.each(Op::IADD, &[&made, &sign])
    }
}
