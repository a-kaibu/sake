//! 種から決まる乱数。

use super::*;

/// 決まった種からの乱数 (SplitMix64)。
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    /// 種 `seed` からの乱数。
    #[must_use]
    pub const fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    /// 次の 64 ビット。
    pub const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `0..n` の値 (`n` が 0 なら 0)。
    pub fn below(&mut self, n: u64) -> u64 {
        self.next().checked_rem(n).unwrap_or(0)
    }

    /// 次の 1 バイト。
    pub const fn byte(&mut self) -> u8 {
        let [byte, ..] = self.next().to_le_bytes();
        byte
    }

    /// 次の 16 ビット。
    pub const fn half(&mut self) -> u16 {
        let [.., a, b] = self.next().to_le_bytes();
        u16::from_le_bytes([a, b])
    }

    /// `items` のどれか (空なら `None`)。65536 個までの表なら全てを選びうる。
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        items.get(usize::from(self.half()).checked_rem(items.len())?).copied()
    }

    /// 次の 32 ビット。
    pub const fn word(&mut self) -> u32 {
        let [.., a, b, c, d] = self.next().to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    /// 偏りの無い真偽。
    pub const fn chance(&mut self) -> bool {
        self.next() & 1 == 1
    }

    /// データの領域 (`code` なら命令の辺りも) を指すことの多い値。
    pub fn value(&mut self, code: bool) -> u32 {
        match self.below(5) {
            0 => self.word(),
            // プログラムの命令の辺り (書き換えが実行中のブロックやこれから走る命令に当たるように)。
            4 if code => CODE.wrapping_add(low32(self.below(0x180))),
            1 => low32(self.below(32)),
            _ => DATA.wrapping_add(low32(self.below(u64::from(END.wrapping_sub(DATA))))),
        }
    }
}
