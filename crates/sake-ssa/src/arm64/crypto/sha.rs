//! SHA-1 と SHA-256 の四段。語を一語の値に取り出して、参照実行器と同じ順に計算する。

use super::super::exec::ArmExec;
use crate::exact::Floats as _;
use crate::ir::vector::Half;
use crate::ir::{Bin, V128, Value};

/// 語の下の 32 ビット。
const LOW: u64 = 0xFFFF_FFFF;

/// SHA-1 の段の混ぜ方。
#[derive(Clone, Copy)]
pub(super) enum Mix {
    Choose,
    Parity,
    Majority,
}

impl ArmExec<'_> {
    /// 四つの 32 ビットの語。上の 32 ビットは 0。
    fn words_of(&mut self, value: V128) -> [Value; 4] {
        let [low, high] = [Half::Low, Half::High].map(|half| self.half(value, half));
        let [a, c] = [low, high].map(|word| self.b.bin_c(Bin::And, word, LOW));
        let [b, d] = [low, high].map(|word| self.b.bin_c(Bin::Shr, word, 32));
        [a, b, c, d]
    }

    /// 四つの語 (上の 32 ビットは 0) を並べた値。
    fn packed_words(&mut self, [a, b, c, d]: [Value; 4]) -> V128 {
        let halves = [(a, b), (c, d)].map(|(low, high)| {
            let raised = self.b.bin_c(Bin::Shl, high, 32);
            self.b.bin(Bin::Or, low, raised)
        });
        self.packed(crate::ir::vector::Packed::Join(halves))
    }

    /// 上の 32 ビットが 0 の語を二つ並べた値。右へずらすと、下の 32 ビットが回した値になる。
    fn twice(&mut self, word: Value) -> Value {
        let raised = self.b.bin_c(Bin::Shl, word, 32);
        self.b.bin(Bin::Or, word, raised)
    }

    /// 三つの右回転の排他的論理和 (下の 32 ビットが答え)。
    fn big_sigma(&mut self, word: Value, amounts: [u64; 3]) -> Value {
        let doubled = self.twice(word);
        let [a, b, c] = amounts.map(|amount| self.b.bin_c(Bin::Shr, doubled, amount));
        let ab = self.b.bin(Bin::Xor, a, b);
        self.b.bin(Bin::Xor, ab, c)
    }

    fn mix(&mut self, mix: Mix, [x, y, z]: [Value; 3]) -> Value {
        match mix {
            Mix::Choose => {
                let differ = self.b.bin(Bin::Xor, y, z);
                let chosen = self.b.bin(Bin::And, differ, x);
                self.b.bin(Bin::Xor, chosen, z)
            }
            Mix::Parity => {
                let first = self.b.bin(Bin::Xor, x, y);
                self.b.bin(Bin::Xor, first, z)
            }
            Mix::Majority => {
                let both = self.b.bin(Bin::And, x, y);
                let either = self.b.bin(Bin::Or, x, y);
                let third = self.b.bin(Bin::And, either, z);
                self.b.bin(Bin::Or, both, third)
            }
        }
    }

    /// 下の 32 ビットの和。
    fn sum(&mut self, terms: &[Value]) -> Value {
        let mut total = self.b.c(0);
        for &term in terms {
            total = self.b.bin(Bin::Add, total, term);
        }
        self.b.bin_c(Bin::And, total, LOW)
    }

    /// SHA1C・SHA1P・SHA1M。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha1_rounds(&mut self, mix: Mix, hash: V128, e: V128, schedule: V128) -> V128 {
        let [mut a, mut b, mut c, mut d] = self.words_of(hash);
        let [mut e, ..] = self.words_of(e);
        for word in self.words_of(schedule) {
            let turned = self.big_sigma_one(a, 27);
            let mixed = self.mix(mix, [b, c, d]);
            let fresh = self.sum(&[e, turned, mixed, word]);
            let lowered = self.big_sigma_one(b, 2);
            let lowered = self.b.bin_c(Bin::And, lowered, LOW);
            (e, d, c, b, a) = (d, c, lowered, a, fresh);
        }
        self.packed_words([a, b, c, d])
    }

    /// 右へ `amount` ビット回した値 (下の 32 ビットが答え)。
    fn big_sigma_one(&mut self, word: Value, amount: u64) -> Value {
        let doubled = self.twice(word);
        self.b.bin_c(Bin::Shr, doubled, amount)
    }

    /// SHA-256 の四段の後の、a から d と e から h。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha256_rounds(&mut self, low: V128, high: V128, schedule: V128) -> [V128; 2] {
        let [mut a, mut b, mut c, mut d] = self.words_of(low);
        let [mut e, mut f, mut g, mut h] = self.words_of(high);
        for word in self.words_of(schedule) {
            let big1 = self.big_sigma(e, [6, 11, 25]);
            let chosen = self.mix(Mix::Choose, [e, f, g]);
            let t = self.sum(&[h, big1, chosen, word]);
            let big0 = self.big_sigma(a, [2, 13, 22]);
            let major = self.mix(Mix::Majority, [a, b, c]);
            let first = self.sum(&[t, big0, major]);
            let fifth = self.sum(&[d, t]);
            (d, c, b, a) = (c, b, a, first);
            (h, g, f, e) = (g, f, e, fifth);
        }
        [self.packed_words([a, b, c, d]), self.packed_words([e, f, g, h])]
    }
}
