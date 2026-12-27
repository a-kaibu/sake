//! ゲストの番地と番号の計算: 語と先頭からの位置の番地、索引の基点、定数のレジスターの範囲。

#[cfg(test)]
mod tests;

use core::ops::Range;

/// 番地 `base` からの `index` 語目。
#[derive(Clone, Copy, Debug)]
pub struct Word {
    /// 先頭の番地。
    pub base: u32,
    /// 何語目か。
    pub index: u32,
}

impl Word {
    /// その番地 (32 ビットで回り込む)。
    ///
    /// # 契約
    /// - 後: `base` に 4 バイトずつ足した番地 @test(sake_d3d9_core::d3d8::address::tests::words_and_bytes_past_a_base)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn address(self) -> u32 {
        self.base.wrapping_add(self.index.wrapping_mul(4))
    }
}

/// 番地 `base` から `skip` バイト後ろ。
#[derive(Clone, Copy, Debug)]
pub struct Past {
    /// 先頭の番地。
    pub base: u32,
    /// バイト数。
    pub skip: u32,
}

impl Past {
    /// 32 ビットの番地空間を回り込んだ番地。
    ///
    /// # 契約
    /// - 後: 和の下の 32 桁 @test(sake_d3d9_core::d3d8::address::tests::words_and_bytes_past_a_base)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn wrapped(self) -> u32 {
        self.base.wrapping_add(self.skip)
    }

    /// 番地空間の中の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 和 @test(sake_d3d9_core::d3d8::address::tests::words_and_bytes_past_a_base)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn checked(self) -> Option<u32> {
        self.base.checked_add(self.skip)
    }
}

/// 索引の全てに基点 `base` を足す (32 ビットで回り込む)。
///
/// # 契約
/// - 後: 索引ごとの和 @test(sake_d3d9_core::d3d8::address::tests::indices_move_by_the_base)
/// - 変える: order
///
/// 篩型で絞らない: どの索引でも
pub fn rebase(order: &mut [u32], base: u32) {
    for index in order {
        *index = index.wrapping_add(base);
    }
}

/// 定数のレジスター `limit` 本の中の、`first` 番から `count` 本。
#[derive(Clone, Copy, Debug)]
pub struct Registers {
    /// 初めの番号。
    pub first: u32,
    /// 本数。
    pub count: u32,
    /// 定数の数。
    pub limit: u32,
}

impl Registers {
    /// 番号の範囲。
    ///
    /// # 契約
    /// - 拒む: 定数の数を超えれば `None`
    /// - 後: `first` から `count` 本 @test(sake_d3d9_core::d3d8::address::tests::registers_stay_inside_the_bank)
    ///
    /// 篩型で絞らない: 番号はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn range(self) -> Option<Range<u32>> {
        let end = self.first.checked_add(self.count).filter(|end| *end <= self.limit)?;
        Some(self.first..end)
    }

    /// 四つの浮動小数点ずつのバイト数。
    ///
    /// # 契約
    /// - 後: 本数の 16 倍 @test(sake_d3d9_core::d3d8::address::tests::registers_stay_inside_the_bank)
    ///
    /// 篩型で絞らない: どの本数でも
    #[must_use]
    pub fn bytes(self) -> usize {
        sake_num::host_len(self.count).saturating_mul(16)
    }
}

/// `words` 語のバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 語の数の 4 倍 @test(sake_d3d9_core::d3d8::address::tests::words_are_four_bytes)
///
/// 篩型で絞らない: どの数でも
#[must_use]
pub fn byte_len(words: usize) -> Option<u32> {
    sake_num::len32(words)?.checked_mul(4)
}

/// 表と裏の面の画素を一つずつ前へ回す。
///
/// # 契約
/// - 後: 先頭の物が末尾へ移り、他は一つ前へ @test(sake_d3d9_core::d3d8::address::tests::the_front_goes_to_the_back)
/// - 変える: ring
///
/// 篩型で絞らない: どの並びでも
pub const fn turn<T>(ring: &mut [T]) {
    if !ring.is_empty() {
        ring.rotate_left(1);
    }
}
