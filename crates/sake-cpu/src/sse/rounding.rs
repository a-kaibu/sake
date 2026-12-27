//! SSE4.1 の浮動小数点の命令: 整数の値への丸め (ROUNDPS・ROUNDPD・ROUNDSS・ROUNDSD) と内積 (DPPS・DPPD)。

use sake_isa::Operands;

use crate::f80::{Exceptions, Rounding};
use crate::ieee::{self, Ieee, Size};
use crate::inst::sse::Lanes;

use super::Mxcsr;
use super::lanes::{lane, width, with_lane};

/// 即値 `control` の丸めの方向。ビット 2 が立てば MXCSR の方向 `current`、他は下位 2 ビット。
const fn direction(control: u8, current: Rounding) -> Rounding {
    if control & 4 != 0 {
        return current;
    }
    match control & 3 {
        0 => Rounding::Nearest,
        1 => Rounding::Down,
        2 => Rounding::Up,
        _ => Rounding::Zero,
    }
}

impl Mxcsr {
    /// ROUNDPS・ROUNDPD・ROUNDSS・ROUNDSD: 二つ目の欄を整数の値へ丸める。スカラーは一つ目の上の欄を残す。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 即値の方向で丸めた値。即値のビット 3 が立てば不正確を起こさない @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ
    #[flux_rs::spec(fn(&mut Self, Lanes, Operands<u128>, u8) -> Result<u128, Exceptions>)]
    pub fn round(&mut self, lanes: Lanes, operands: Operands<u128>, control: u8) -> Result<u128, Exceptions> {
        let mode = self.mode();
        let rounding = direction(control, mode.rounding);
        let size = lanes.size();
        self.each_lane(lanes, operands.a, operands.b, |_, value| {
            let result = ieee::integral(size, value, rounding, mode.daz);
            let suppressed = if control & 8 == 0 { Exceptions::NONE } else { Exceptions::PRECISION };
            Ieee::exact(result.bits, Exceptions::from_bits(result.raised.bits() & !suppressed.bits()))
        })
    }

    /// DPPS (`size` が単精度) と DPPD: 即値の上の 4 ビットが選ぶ欄の積の和を、下の 4 ビットが選ぶ欄に置く (他は +0)。
    /// 例外は、掛け算、足し算の一段目、二段目のそれぞれの後に調べる。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その段の例外 (#XM。そこまでのフラグは立てた後)
    /// - 後: 内積を置いた値 @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ
    #[flux_rs::spec(fn(&mut Self, Size, Operands<u128>, u8) -> Result<u128, Exceptions>)]
    pub fn dot_product(&mut self, size: Size, operands: Operands<u128>, control: u8) -> Result<u128, Exceptions> {
        let mode = self.mode();
        let bits = width(size).1;
        let product = |index: u32| {
            if control.unbounded_shr(index.saturating_add(4)) & 1 == 0 {
                return Ieee::exact(0, Exceptions::NONE);
            }
            ieee::mul(size, Operands { a: lane(operands.a, bits, index), b: lane(operands.b, bits, index) }, mode)
        };
        let sum = |a: Ieee, b: Ieee| ieee::add(size, Operands { a: a.bits, b: b.bits }, false, mode);
        // 和は欄ごとに求める。値はどの欄も同じだが、足す順が欄で違い、NaN が二つあるとき残る方 (先に足す方) が欄で違う。
        // 順は実 CPU の答え: DPPS の欄 0 は (t1+t0)+(t3+t2)、欄 1 は (t0+t1)+(t2+t3)、欄 2・3 は欄 0・1 の二つの組を
        // 入れ替えたもの。DPPD の欄 0 は t0+t1、欄 1 は t1+t0。
        let sums = match size {
            Size::Single => {
                let products = [product(0), product(1), product(2), product(3)];
                self.settle(&products)?;
                let [a, b, c, d] = products;
                let pairs = [sum(b, a), sum(a, b), sum(d, c), sum(c, d)];
                self.settle(&pairs)?;
                let [p, q, r, t] = pairs;
                let totals = [sum(p, r), sum(q, t), sum(r, p), sum(t, q)];
                self.settle(&totals)?;
                totals
            }
            Size::Double => {
                let products = [product(0), product(1)];
                self.settle(&products)?;
                let [a, b] = products;
                let totals = [sum(a, b), sum(b, a)];
                self.settle(&totals)?;
                let zero = Ieee::exact(0, Exceptions::NONE);
                let [p, q] = totals;
                [p, q, zero, zero]
            }
        };
        Ok((0u32..).zip(sums).fold(0, |value, (index, total)| {
            let chosen = control.unbounded_shr(index) & 1 != 0;
            with_lane(value, bits, index, if chosen { total.bits } else { 0 })
        }))
    }
}
