//! 突き合わせの始めの状態を作る、種から決まる数の列。

use sake_harness::Rng;

use crate::cases::{DATA, DATA_END, READ_ONLY};

/// 種から決まる数の列。
pub struct Numbers(Rng);

impl Numbers {
    pub const fn new(seed: u64) -> Numbers {
        Numbers(Rng::new(seed))
    }

    pub const fn next(&mut self) -> u64 {
        self.0.next()
    }

    /// 0 から `end` の手前。
    pub fn below(&mut self, end: u64) -> u64 {
        self.0.below(end)
    }

    /// 演算の端の値を多く含む値。
    pub fn value(&mut self) -> u64 {
        const EDGES: [u64; 12] = [0, 1, 2, 0x7F, 0x80, 0x7FFF, 0x8000, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, i64::MIN.cast_unsigned(), u64::MAX];
        match self.below(4) {
            0 => EDGES[usize::try_from(self.below(12)).unwrap()],
            1 => EDGES[usize::try_from(self.below(12)).unwrap()] | (self.next() << 32),
            _ => self.next(),
        }
    }

    /// SIMD のレジスタの値。要素の幅を一つ選び、浮動小数点と整数の端の値と、1 の近くの値を多く含める。
    pub fn vector(&mut self) -> u128 {
        const HALVES: [u64; 8] = [0, 1, 0x3FF, 0x400, 0x7BFF, 0x7C00, 0x7C01, 0x7E00];
        const SINGLES: [u64; 12] = [
            0, 1, 0x7F_FFFF, 0x80_0000, 0x3F80_0000, 0x4000_0000, 0x4F00_0000, 0x7F7F_FFFF, 0x7F80_0000, 0x7F80_0001, 0x7FC0_0000, 0x7FFF_FFFF,
        ];
        const DOUBLES: [u64; 12] = [
            0,
            1,
            0xF_FFFF_FFFF_FFFF,
            0x10_0000_0000_0000,
            0x3FF0_0000_0000_0000,
            0x4000_0000_0000_0000,
            0x43E0_0000_0000_0000,
            0x7FEF_FFFF_FFFF_FFFF,
            0x7FF0_0000_0000_0000,
            0x7FF0_0000_0000_0001,
            0x7FF8_0000_0000_0000,
            0x7FFF_FFFF_FFFF_FFFF,
        ];
        let (bits, edges, one, spread): (usize, _, u64, u64) = match self.below(5) {
            0 => (16, &HALVES[..], 0x3C00, 0x1000),
            1 | 2 => (32, &SINGLES[..], 0x3F80_0000, 0x0200_0000),
            3 => (64, &DOUBLES[..], 0x3FF0_0000_0000_0000, 0x0040_0000_0000_0000),
            _ => return u128::from(self.value()) << 64 | u128::from(self.value()),
        };
        let unused = 64usize.wrapping_sub(bits);
        let mut whole = 0;
        for at in (0..128).step_by(bits) {
            let sign = self.below(2).rotate_right(1) >> unused;
            let element = match self.below(4) {
                0 => edges[usize::try_from(self.below(u64::try_from(edges.len()).unwrap())).unwrap()] | sign,
                1 | 2 => one.wrapping_sub(spread >> 1).wrapping_add(self.below(spread)) | sign,
                _ => self.next() >> unused,
            };
            whole |= u128::from(element) << at;
        }
        whole
    }

    /// 触れる番地。多くは読み書きできる頁の中で、残りは頁の境と、書けない頁と、無い頁。
    pub fn pointer(&mut self) -> u64 {
        let at = match self.below(16) {
            0 => self.below(48).wrapping_add(READ_ONLY - 24),
            1 => self.below(48).wrapping_add(DATA_END - 24),
            2 => self.below(0x1000).wrapping_add(READ_ONLY),
            _ => self.below(0x1E00).wrapping_add(DATA + 0x100),
        };
        let at = match self.below(6) {
            0 => at,
            1 => at & !7,
            _ => at & !15,
        };
        // 上の 8 ビットの札は、番地の選び方に使われない。
        if self.below(8) == 0 { at | self.next() << 56 } else { at }
    }
}
