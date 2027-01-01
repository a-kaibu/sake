//! 64 ビットどうしの、桁上がりの無い積。32 ビットの積を三つ (Karatsuba)、各積は 4 ビットおきに間を空けた整数の掛け算で作る。

use sake_arm64::Vreg;

use super::super::exec::ArmExec;
use crate::exact::Floats as _;
use crate::ir::vector::{Half, Packed};
use crate::ir::{Bin, V128, Value};

/// 下から 4 ビットおきの位置 (`class` は 0 から 3)。
const fn spaced(class: u64) -> u64 {
    0x1111_1111_1111_1111 << (class % 4)
}

impl ArmExec<'_> {
    /// 32 ビットどうしの積。4 ビットおきに取り出すと、各位置の和は 8 以下で次の取り出す位置へ桁が上がらない。
    fn carryless_half(&mut self, x: Value, y: Value) -> Value {
        let [xs, ys] = [x, y].map(|word| [0, 1, 2, 3].map(|class| self.b.bin_c(Bin::And, word, spaced(class))));
        let mut product = self.b.c(0);
        for (class, bits) in (0..4_usize).zip(0_u64..) {
            let mut column = self.b.c(0);
            for (at, x) in xs.into_iter().enumerate() {
                // 番号の和が class になる相手。
                if let Some(&y) = ys.get(class.wrapping_add(4).wrapping_sub(at) % 4) {
                    let term = self.b.bin(Bin::Mul, x, y);
                    column = self.b.bin(Bin::Xor, column, term);
                }
            }
            let mask = spaced(bits);
            let kept = self.b.bin_c(Bin::And, column, mask);
            product = self.b.bin(Bin::Or, product, kept);
        }
        product
    }

    /// PMULL・PMULL2 (1Q)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn polynomial_long(&mut self, high: bool, registers: [Vreg; 2]) -> V128 {
        let half = if high { Half::High } else { Half::Low };
        let [a, b] = registers.map(|reg| {
            let value = self.v(reg);
            self.half(value, half)
        });
        let [a0, b0] = [a, b].map(|word| self.b.bin_c(Bin::And, word, 0xFFFF_FFFF));
        let [a1, b1] = [a, b].map(|word| self.b.bin_c(Bin::Shr, word, 32));
        let bottom = self.carryless_half(a0, b0);
        let top = self.carryless_half(a1, b1);
        let (folded_a, folded_b) = (self.b.bin(Bin::Xor, a0, a1), self.b.bin(Bin::Xor, b0, b1));
        let crossed = self.carryless_half(folded_a, folded_b);
        let outer = self.b.bin(Bin::Xor, bottom, top);
        let middle = self.b.bin(Bin::Xor, crossed, outer);
        let raised = self.b.bin_c(Bin::Shl, middle, 32);
        let lowered = self.b.bin_c(Bin::Shr, middle, 32);
        let low = self.b.bin(Bin::Xor, bottom, raised);
        let high = self.b.bin(Bin::Xor, top, lowered);
        self.packed(Packed::Join([low, high]))
    }
}
