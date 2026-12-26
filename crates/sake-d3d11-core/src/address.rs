//! 並びの要素の番地、口の番号、バイト列の窓。ゲストの引数から作る位置の計算で、32 ビットを越える番地は作らない。

use std::ops::Range;

/// `base` から `stride` バイトずつ並ぶ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    /// 最初の番地。
    pub base: u32,
    /// 一つの歩幅。
    pub stride: u32,
}

impl Table {
    /// `index` 番の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを越えれば `None`
    /// - 後: 先頭に番号と歩幅の積を足した値 @test(entries_are_a_stride_apart)
    ///
    /// 篩型で絞らない: どの番号でも定まる (越えれば作らない)
    #[must_use]
    pub const fn at(self, index: u32) -> Option<u32> {
        match index.checked_mul(self.stride) {
            Some(offset) => self.base.checked_add(offset),
            None => None,
        }
    }
}

/// 番号 `start` からの `count` 個の口 (段や枚の番号も)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots {
    /// 最初の番号。
    pub start: u32,
    /// 数。
    pub count: u32,
}

impl Slots {
    /// `at` 番目の番号。32 ビットを越えれば一番大きい番号に留まる (どの口でもない)。
    #[must_use]
    pub const fn nth(self, at: u32) -> u32 {
        self.start.saturating_add(at)
    }

    /// 番号の範囲。
    #[must_use]
    pub const fn range(self) -> Range<u32> {
        self.start..self.nth(self.count)
    }

    /// 並びの番号を順に (2 の 32 乗で折り返す)。
    #[must_use]
    pub fn wrapped(self) -> Vec<u32> {
        (0..self.count).map(|at| self.start.wrapping_add(at)).collect()
    }

    /// 全ての口が `limit` 個の中にあるか。
    #[must_use]
    pub const fn fits(self, limit: u32) -> bool {
        match self.start.checked_add(self.count) {
            Some(end) => end <= limit,
            None => false,
        }
    }

    /// `limit` 個の中にある分の数に切る。
    #[must_use]
    pub const fn clipped(self, limit: u32) -> u32 {
        let room = limit.saturating_sub(self.start);
        if self.count < room { self.count } else { room }
    }
}

/// ポインタ `count` 個のバイト数。
#[must_use]
pub fn words(count: u32) -> Option<usize> {
    usize::try_from(count).ok()?.checked_mul(4)
}

/// ステンシルの参照値の使うビット (下の 8 ビット)。
#[must_use]
pub const fn stencil_reference(value: u32) -> u32 {
    value & 0xFF
}

/// バイト列の窓: `offset` から `len` バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 先頭。
    pub offset: u32,
    /// バイト数。
    pub len: usize,
}

impl Window {
    /// 列の長さに関わらない位置の範囲。
    fn range(self) -> Option<Range<usize>> {
        let start = usize::try_from(self.offset).ok()?;
        Some(start..start.checked_add(self.len)?)
    }

    /// `bytes` の窓の中身。
    ///
    /// # 契約
    /// - 拒む: 窓が列に収まらなければ `None`
    /// - 後: 窓の長さの中身 @test(a_window_is_inside_or_nothing)
    ///
    /// 篩型で絞らない: どの窓でも定まる (外は読まない)
    #[must_use]
    pub fn of(self, bytes: &[u8]) -> Option<&[u8]> {
        bytes.get(self.range()?)
    }

    /// `bytes` の窓の書ける中身。
    ///
    /// # 契約
    /// - 拒む: 窓が列に収まらなければ `None`
    /// - 後: 窓の長さの中身 @test(a_window_is_inside_or_nothing)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: どの窓でも定まる (外は渡さない)
    pub fn of_mut(self, bytes: &mut [u8]) -> Option<&mut [u8]> {
        bytes.get_mut(self.range()?)
    }
}

#[cfg(test)]
mod tests;
