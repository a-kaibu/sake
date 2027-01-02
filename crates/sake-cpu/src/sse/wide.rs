//! VEX の 256 ビットの浮動小数点の演算: 二つの 128 ビットの半分を合わせた欄の例外を、一つの命令の例外として扱う。

use sake_isa::Operands;

use crate::f80::Exceptions;
use crate::ieee::Ieee;
use crate::inst::sse::{Float, Lanes};

use super::lanes::{lane, shape, with_lane};
use super::{Mxcsr, float};

impl Mxcsr {
    /// 下の半分と上の半分の欄の並び `lanes` に `op` を当てる。どちらの半分の例外も、書く値を決める前に一度に調べる。
    ///
    /// # 契約
    /// - 拒む: 隠していない浮動小数点の例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外をフラグへ足し、(下の半分, 上の半分) の値を返す @test(random_avx_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(random_avx_instructions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Float, Lanes, Operands<u128>, Operands<u128>) -> Result<(u128, u128), Exceptions>)]
    pub fn float_halves(&mut self, op: Float, lanes: Lanes, low: Operands<u128>, high: Operands<u128>) -> Result<(u128, u128), Exceptions> {
        let mode = self.mode();
        let (count, bits) = shape(lanes);
        let mut results = [Ieee::exact(0, Exceptions::NONE); 8];
        let mut values = [low.a, high.a];
        let mut slots = results.iter_mut();
        for (value, operands) in values.iter_mut().zip([low, high]) {
            for (index, slot) in (0..count).zip(&mut slots) {
                *slot = float(op, lanes.size(), Operands { a: lane(operands.a, bits, index), b: lane(operands.b, bits, index) }, mode);
                *value = with_lane(*value, bits, index, slot.bits);
            }
        }
        // 使った欄は二つの半分の欄の数 (多くて 8)。
        self.settle(results.split_at(crate::u32_to_usize(count).saturating_mul(2).min(8)).0)?;
        let [low, high] = values;
        Ok((low, high))
    }
}
