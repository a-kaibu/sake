//! ゲストのメモリの並びの番地と長さ、一ビットずつの画像のバイト。番地は 32 ビットの値。

use core::ops::Range;

use crate::pixel::Store;

/// 番地 `start` から `stride` バイトごとに並ぶもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    /// 初めの番地。
    pub start: u32,
    /// 一つのバイト数。
    pub stride: u32,
}

impl Places {
    /// 番地 `start` から一バイトごとの並び。
    ///
    /// # 契約
    /// - 後: 刻みは 1 @test(sake-gl memory::tests::places_step_by_their_stride)
    #[must_use]
    pub const fn bytes(start: u32) -> Places {
        Places { start, stride: 1 }
    }

    /// 番地 `start` から四バイトごとの並び。
    ///
    /// # 契約
    /// - 後: 刻みは 4 @test(sake-gl memory::tests::places_step_by_their_stride)
    #[must_use]
    pub const fn words(start: u32) -> Places {
        Places { start, stride: 4 }
    }

    /// `index` 番目の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る足し算の番地 @test(sake-gl memory::tests::places_step_by_their_stride)
    #[must_use]
    pub const fn at(self, index: u32) -> u32 {
        self.start.wrapping_add(index.wrapping_mul(self.stride))
    }

    /// `index` 番目の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットを超えれば `None`
    /// - 後: [`Places::at`] と同じ番地 @test(sake-gl memory::tests::places_step_by_their_stride)
    #[must_use]
    pub const fn checked(self, index: u32) -> Option<u32> {
        match index.checked_mul(self.stride) {
            Some(offset) => self.start.checked_add(offset),
            None => None,
        }
    }

    /// 64 ビットで数えた位置 `offset` の番地。
    ///
    /// # 契約
    /// - 後: 位置の下の 32 ビットを足した番地 @test(sake-gl memory::tests::places_step_by_their_stride)
    #[must_use]
    pub const fn wrapped(self, offset: u64) -> u32 {
        self.start.wrapping_add(crate::number::word(offset & 0xffff_ffff))
    }

    /// `count` 個のバイト数。
    ///
    /// # 契約
    /// - 後: 32 ビットで飽和する積 @test(sake-gl memory::tests::places_step_by_their_stride)
    #[must_use]
    pub const fn length(self, count: u32) -> u32 {
        count.saturating_mul(self.stride)
    }

    /// 触れられなかった番地 `fault` の前にある、初めから一つずつの続きのバイト数。
    ///
    /// # 契約
    /// - 後: 刻みの倍数で、`fault` までの長さ以下。刻みが 0 なら 0 @test(sake-gl memory::tests::faults_keep_whole_groups)
    #[must_use]
    pub const fn before(self, fault: u32) -> u32 {
        let reached = fault.wrapping_sub(self.start);
        match reached.checked_rem(self.stride) {
            Some(rest) => reached.saturating_sub(rest),
            None => 0,
        }
    }
}

/// 画素を読む順 `order` (バイトの位置) の一つの画素のバイト数。
///
/// # 契約
/// - 後: 最も大きい位置の次 (飽和)。順が無ければ 0 @test(sake-gl memory::tests::faults_keep_whole_groups)
#[must_use]
pub fn group_size(order: &[u32]) -> u32 {
    order.iter().fold(0, |last, offset| offset.saturating_add(1).max(last))
}

/// 続きの範囲 `span` の数。
///
/// # 契約
/// - 後: 終わりが初めより前なら 0 @test(sake-gl memory::tests::batches_cover_every_item)
#[must_use]
pub const fn span_length(span: &Range<u32>) -> u32 {
    span.end.saturating_sub(span.start)
}

/// まとめて扱う一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Batch {
    /// 初めの番目。
    pub start: u32,
    /// 数。
    pub count: u32,
}

impl Batch {
    /// `first` から数えた番号の範囲。
    ///
    /// # 契約
    /// - 後: `first + start` から `count` 個 (飽和) @test(sake-gl memory::tests::batches_cover_every_item)
    #[must_use]
    pub const fn range(self, first: u32) -> Range<u32> {
        let from = first.saturating_add(self.start);
        from..from.saturating_add(self.count)
    }
}

/// `count` 個を `size` 個ずつに分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Batches {
    /// 全部の数。
    pub count: u32,
    /// 一つ分の数。
    pub size: u32,
}

impl Batches {
    /// 分けたもの。
    ///
    /// # 契約
    /// - 後: 順に並べると 0 から `count` まで。どれも 1 個以上 `size` 個以下。`size` が 0 なら 1 個ずつ @test(sake-gl memory::tests::batches_cover_every_item)
    #[must_use]
    pub fn split(self) -> Vec<Batch> {
        let size = self.size.max(1);
        (0..self.count).step_by(crate::number::index(size)).map(|start| Batch { start, count: self.count.saturating_sub(start).min(size) }).collect()
    }
}

/// 番号 `first` から続く名前のうちの `batch` 個分の、バイトの並び。
///
/// # 契約
/// - 後: 名前を 4 バイトずつ、小さい端から @test(sake-gl memory::tests::batches_cover_every_item)
#[must_use]
pub fn name_bytes(first: u32, batch: &Batch) -> Vec<u8> {
    batch.range(first).flat_map(u32::to_le_bytes).collect()
}

/// 名前の並び `names` のバイト。
///
/// # 契約
/// - 後: 名前を 4 バイトずつ、小さい端から @test(sake-gl memory::tests::batches_cover_every_item)
#[must_use]
pub fn name_list(names: &[u32]) -> Vec<u8> {
    names.iter().copied().flat_map(u32::to_le_bytes).collect()
}

/// 一ビットずつの画像の、一つのバイトへ書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bits {
    /// 書くビット。残すビットは 0。
    pub value: u8,
    /// 画素が無いので残すビット。
    pub kept: u8,
}

impl Bits {
    /// 今のバイトが `held` のときに書くバイト。
    ///
    /// # 契約
    /// - 後: 残すビットは `held`、他は `value` @test(sake-gl memory::tests::unfilled_bits_keep_the_held_byte)
    #[must_use]
    pub const fn over(self, held: u8) -> u8 {
        self.value | (held & self.kept)
    }
}

/// 同じ所を、下地を 0 と 1 にして二度作ったバイト。違うビットは画素の無いビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Twice {
    /// 下地を 0 にした値。
    pub zeros: u8,
    /// 下地を 1 にした値。
    pub ones: u8,
}

impl Twice {
    /// 書く値。
    ///
    /// # 契約
    /// - 後: 画素の無いビットを残す @test(sake-gl memory::tests::unfilled_bits_keep_the_held_byte)
    #[must_use]
    pub const fn bits(self) -> Bits {
        Bits { value: self.zeros, kept: self.ones & !self.zeros }
    }
}

impl Store {
    /// 行のバイト `bytes` の `first` 番目の画素からの 32 画素の、立っているビット。
    ///
    /// # 契約
    /// - 後: 左の画素が下のビット。バイトの足りない画素は 0 @test(sake-gl memory::tests::scattered_bits_are_gathered_back)
    #[must_use]
    pub fn gathered(&self, bytes: &[u8], first: usize) -> u32 {
        (0..32u8).zip(first..).fold(0, |bits, (x, at)| {
            let lit = bytes.get(at / 8).is_some_and(|byte| byte & self.bit(at) != 0);
            bits | (u32::from(lit) << (x & 31))
        })
    }

    /// `len` バイトの行の `first` 番目の画素から 32 画素に `bits` を置いた、書くバイト。
    ///
    /// # 契約
    /// - 後: 画素の無いビットは残す。行に入らない画素は置かない @test(sake-gl memory::tests::scattered_bits_are_gathered_back)
    #[must_use]
    pub fn scattered(&self, bits: u32, first: usize, len: u64) -> Vec<Bits> {
        let mut row = vec![Bits { value: 0, kept: u8::MAX }; crate::number::index(crate::number::word(len))];
        for (x, at) in (0..32u8).zip(first..) {
            if let Some(Bits { value, kept }) = row.get_mut(at / 8) {
                let mask = self.bit(at);
                *kept &= !mask;
                *value |= if bits >> (x & 31) & 1 == 0 { 0 } else { mask };
            }
        }
        row
    }
}

#[cfg(test)]
mod tests;
