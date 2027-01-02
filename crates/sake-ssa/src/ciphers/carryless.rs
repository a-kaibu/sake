//! 64 ビットどうしの、桁上がりの無い積。32 ビットの積を三つ (Karatsuba)、各積は 4 ビットおきに間を空けた整数の掛け算で作る。

use super::Ciphers;
use crate::ir::vector::Packed;
use crate::ir::{Bin, V128, Value};

/// 下から 4 ビットおきの位置 (`class` は 0 から 3)。
const fn spaced(class: u64) -> u64 {
    0x1111_1111_1111_1111 << (class % 4)
}

/// 桁上がりの無い積。
pub(crate) trait Carryless: Ciphers {
    /// 一語と定数の二項演算の値。
    fn with(&mut self, op: Bin, a: Value, constant: u64) -> Value {
        let b = self.number(constant);
        self.word(op, a, b)
    }

    /// 32 ビットどうしの積。4 ビットおきに取り出すと、各位置の和は 8 以下で次の取り出す位置へ桁が上がらない。
    fn carryless_half(&mut self, x: Value, y: Value) -> Value {
        let [xs, ys] = [x, y].map(|word| [0, 1, 2, 3].map(|class| {
            let mask = self.number(spaced(class));
            self.word(Bin::And, word, mask)
        }));
        let mut product = self.number(0);
        for (class, bits) in (0..4_usize).zip(0_u64..) {
            let mut column = self.number(0);
            for (at, x) in xs.into_iter().enumerate() {
                // 番号の和が class になる相手。
                if let Some(&y) = ys.get(class.wrapping_add(4).wrapping_sub(at) % 4) {
                    let term = self.word(Bin::Mul, x, y);
                    column = self.word(Bin::Xor, column, term);
                }
            }
            let mask = self.number(spaced(bits));
            let kept = self.word(Bin::And, column, mask);
            product = self.word(Bin::Or, product, kept);
        }
        product
    }

    /// 一語 `a` と `b` の桁上がりの無い 128 ビットの積。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    fn carryless_words(&mut self, a: Value, b: Value) -> V128 {
        let [a0, b0] = [a, b].map(|word| self.with(Bin::And, word, 0xFFFF_FFFF));
        let [a1, b1] = [a, b].map(|word| self.with(Bin::Shr, word, 32));
        let bottom = self.carryless_half(a0, b0);
        let top = self.carryless_half(a1, b1);
        let (folded_a, folded_b) = (self.word(Bin::Xor, a0, a1), self.word(Bin::Xor, b0, b1));
        let crossed = self.carryless_half(folded_a, folded_b);
        let outer = self.word(Bin::Xor, bottom, top);
        let middle = self.word(Bin::Xor, crossed, outer);
        let raised = self.with(Bin::Shl, middle, 32);
        let lowered = self.with(Bin::Shr, middle, 32);
        let low = self.word(Bin::Xor, bottom, raised);
        let high = self.word(Bin::Xor, top, lowered);
        self.vector(Packed::Join([low, high]))
    }
}

impl<T: Ciphers> Carryless for T {}
