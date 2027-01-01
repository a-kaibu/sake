//! AES。置き換えは 16 個の値の表の引き (Wasm の swizzle) を 16 枚重ね、行と列の移動はバイトの並べ替えで作る。

use sake_arm64::crypto::{restore, substitute};
use sake_arm64::inst::Lane;
use sake_num::{Absent, OrAbsent as _};

use super::super::exec::ArmExec;
use crate::ir::V128;
use crate::ir::vector::VectorBin;

/// ShiftRows で各位置に来るバイトの番号。
const ROWS: [u8; 16] = [0, 5, 10, 15, 4, 9, 14, 3, 8, 13, 2, 7, 12, 1, 6, 11];

/// InvShiftRows で各位置に来るバイトの番号。
const UNROWS: [u8; 16] = [0, 13, 10, 7, 4, 1, 14, 11, 8, 5, 2, 15, 12, 9, 6, 3];

/// 置き換えの表を、上の 4 ビットごとの 16 個の値に分けたもの。
const fn tables(inverse: bool) -> [u128; 16] {
    let mut rows = [0; 16];
    let (mut rest, mut value): (&mut [u128], u8) = (&mut rows, 0);
    while let Some((row, after)) = rest.split_first_mut() {
        let mut bytes = [0; 16];
        let mut slots: &mut [u8] = &mut bytes;
        while let Some((slot, remaining)) = slots.split_first_mut() {
            *slot = if inverse { restore(value) } else { substitute(value) };
            value = value.wrapping_add(1);
            slots = remaining;
        }
        *row = u128::from_le_bytes(bytes);
        rest = after;
    }
    rows
}

/// SubBytes と InvSubBytes の表。
const TABLES: [[u128; 16]; 2] = [tables(false), tables(true)];

impl ArmExec<'_> {
    /// AESE (`inverse` なら AESD)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn substitute_round(&mut self, inverse: bool, state: V128, key: V128) -> V128 {
        let mixed = self.both(VectorBin::Xor, state, key);
        let rows = if inverse { UNROWS } else { ROWS };
        let moved = self.arranged(Lane::B, [mixed; 2], |at| rows.get(usize::from(at)).copied().absent(Absent::PastEnd, at));
        let mut result = self.constant(0);
        let [forward, backward] = TABLES;
        for (high, values) in (0_u8..).zip(if inverse { backward } else { forward }) {
            // 番号が表の 16 個の外なら swizzle は 0 を返すので、当たる表は一つだけ。
            let base = self.all(Lane::B, u64::from(high.wrapping_mul(16)));
            let index = self.both(VectorBin::Sub(super::super::vector::width(Lane::B)), moved, base);
            let values = self.constant(values);
            let found = self.both(VectorBin::Swizzle, values, index);
            result = self.both(VectorBin::Or, result, found);
        }
        result
    }

    /// GF(2^8) で、各バイトに x を掛ける。
    fn doubled_bytes(&mut self, value: V128) -> V128 {
        let lane = super::super::vector::width(Lane::B);
        let shifted = self.both(VectorBin::Add(lane), value, value);
        let zero = self.constant(0);
        let carried = self.both(VectorBin::Greater(lane), zero, value);
        let polynomial = self.all(Lane::B, 0x1B);
        let reduction = self.both(VectorBin::And, carried, polynomial);
        self.both(VectorBin::Xor, shifted, reduction)
    }

    /// 各列の中で、`ahead` バイト先のバイトを持ってくる。
    fn turned(&mut self, value: V128, ahead: u8) -> V128 {
        self.arranged(Lane::B, [value; 2], |at| (at & !3) | (at.wrapping_add(ahead) & 3))
    }

    /// AESMC: 2a ^ 3b ^ c ^ d = 2(a ^ b) ^ b ^ c ^ d。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn mix_columns(&mut self, value: V128) -> V128 {
        let [one, two, three] = [1, 2, 3].map(|ahead| self.turned(value, ahead));
        let pair = self.both(VectorBin::Xor, value, one);
        let mut result = self.doubled_bytes(pair);
        for rest in [one, two, three] {
            result = self.both(VectorBin::Xor, result, rest);
        }
        result
    }

    /// AESIMC: 二つ離れたバイトとの和の 4 倍を足してから、列を混ぜる。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ値 @test(arm64_crypto_matches_the_reference)
    pub(super) fn unmix_columns(&mut self, value: V128) -> V128 {
        let two = self.turned(value, 2);
        let pair = self.both(VectorBin::Xor, value, two);
        let twice = self.doubled_bytes(pair);
        let quadruple = self.doubled_bytes(twice);
        let prepared = self.both(VectorBin::Xor, value, quadruple);
        self.mix_columns(prepared)
    }
}
