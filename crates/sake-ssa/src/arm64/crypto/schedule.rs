//! SHA の語の並びの命令と SHA1H。32 ビットの欄の演算で作る。

use sake_arm64::inst::Lane;
use sake_cpu::inst::sse::Shift;

use super::super::exec::ArmExec;
use super::super::vector::width;
use crate::ir::V128;
use crate::ir::vector::VectorBin;

/// 二つの値の 32 ビットの欄を、番号 (二つ目の値の欄は 4 から) の順に並べる。
const fn words(from: [u8; 4]) -> impl Fn(u8) -> u8 {
    move |at| {
        let [a, b, c, d] = from;
        match at {
            0 => a,
            1 => b,
            2 => c,
            _ => d,
        }
    }
}

impl ArmExec<'_> {
    fn add_words(&mut self, a: V128, b: V128) -> V128 {
        self.both(VectorBin::Add(width(Lane::S)), a, b)
    }

    /// 各欄を右へ `amount` ビット回す。
    fn turned_words(&mut self, value: V128, amount: u32) -> V128 {
        let right = self.moved(Shift::Right, Lane::S, value, amount);
        let left = self.moved(Shift::Left, Lane::S, value, 32_u32.saturating_sub(amount));
        self.both(VectorBin::Or, right, left)
    }

    /// 二つの回転と一つのシフトの排他的論理和 (SHA-256 の小文字の sigma)。
    fn sigma(&mut self, value: V128, [first, second, shift]: [u32; 3]) -> V128 {
        let a = self.turned_words(value, first);
        let b = self.turned_words(value, second);
        let c = self.moved(Shift::Right, Lane::S, value, shift);
        let ab = self.both(VectorBin::Xor, a, b);
        self.both(VectorBin::Xor, ab, c)
    }

    /// SHA1H。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha1_rotate(&mut self, value: V128) -> V128 {
        let turned = self.turned_words(value, 2);
        let lowest = self.constant(u128::from(u32::MAX));
        self.both(VectorBin::And, turned, lowest)
    }

    /// SHA1SU0。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha1_schedule0(&mut self, [d, n, m]: [V128; 3]) -> V128 {
        let across = self.arranged(Lane::S, [d, n], words([2, 3, 4, 5]));
        let first = self.both(VectorBin::Xor, across, d);
        self.both(VectorBin::Xor, first, m)
    }

    /// SHA1SU1。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha1_schedule1(&mut self, [d, n]: [V128; 2]) -> V128 {
        let zero = self.constant(0);
        let lowered = self.arranged(Lane::S, [n, zero], words([1, 2, 3, 4]));
        let mixed = self.both(VectorBin::Xor, d, lowered);
        let once = self.turned_words(mixed, 31);
        // 一番上の語は、仕上がった一番下の語をもう一度回した値を足す。
        let lowest = self.arranged(Lane::S, [once, zero], words([4, 4, 4, 0]));
        let again = self.turned_words(lowest, 31);
        self.both(VectorBin::Xor, once, again)
    }

    /// SHA256SU0。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha256_schedule0(&mut self, [d, n]: [V128; 2]) -> V128 {
        let next = self.arranged(Lane::S, [d, n], words([1, 2, 3, 4]));
        let added = self.sigma(next, [7, 18, 3]);
        self.add_words(d, added)
    }

    /// SHA256SU1。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn sha256_schedule1(&mut self, [d, n, m]: [V128; 3]) -> V128 {
        let seventh = self.arranged(Lane::S, [n, m], words([1, 2, 3, 4]));
        let base = self.add_words(d, seventh);
        let zero = self.constant(0);
        // 下の二語は三つ目の上の二語の sigma、上の二語は仕上がった下の二語の sigma を足す。
        let upper = self.arranged(Lane::S, [m, zero], words([2, 3, 4, 4]));
        let first = self.sigma(upper, [17, 19, 10]);
        let low = self.add_words(base, first);
        let done = self.arranged(Lane::S, [low, zero], words([4, 4, 0, 1]));
        let second = self.sigma(done, [17, 19, 10]);
        let high = self.add_words(base, second);
        self.arranged(Lane::S, [low, high], words([0, 1, 6, 7]))
    }
}
