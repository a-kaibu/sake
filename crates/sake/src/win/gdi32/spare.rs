//! 装置のビットマップの画素の、色に使わない上の 8 ビット。

use super::{Device, Format};

/// 装置のビットマップの画素の、色に使わない上の 8 ビット。描画は 32 ビットの DIB と同じく画素の 32 ビットの全てを
/// 書く (Windows 実機 guest/ddbtops.golden)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spare {
    /// 全て 0。
    Zero,
    /// 画素ごとの値。
    Kept(Vec<u8>),
}

impl Device {
    /// 画素の範囲 `range` の上の 8 ビットを `top` にする。
    ///
    /// # 契約
    /// - 後: 32 ビットの形式なら範囲の画素の値が `top`。他の画素と白黒の形式は変えない @test(sake::guests compatbits::the_default_host_matches_windows) @kani(gdi_spare_painted)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲はどの値でも (ビットマップの外は書かない)
    #[flux_rs::spec(fn(&mut Self, core::ops::Range<usize>, u8))]
    pub(super) fn paint_spare(&mut self, range: core::ops::Range<usize>, top: u8) {
        if self.format == Format::Mono || self.spare == Spare::Zero && top == 0 {
            return;
        }
        if self.spare == Spare::Zero {
            self.spare = Spare::Kept(vec![0; self.pixels.len()]);
        }
        if let Spare::Kept(tops) = &mut self.spare
            && let Some(slots) = tops.get_mut(range)
        {
            slots.fill(top);
        }
    }

    /// `start` 番目の画素からの上の 8 ビットを、画素 4 バイトずつの並び `bytes` の 4 番目のバイトにする。
    ///
    /// # 契約
    /// - 後: 32 ビットの形式なら `bytes` の画素の値がその 4 番目のバイト。他の画素と白黒の形式は変えない @test(sake::guests ddbtops::the_default_host_matches_windows) @kani(gdi_spare_written)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (ビットマップの外は書かない)
    #[flux_rs::spec(fn(&mut Self, usize, &[u8]))]
    pub(super) fn write_spare(&mut self, start: usize, bytes: &[u8]) {
        let quads = bytes.as_chunks::<4>().0;
        if self.format == Format::Mono || self.spare == Spare::Zero && quads.iter().all(|quad| quad[3] == 0) {
            return;
        }
        if self.spare == Spare::Zero {
            self.spare = Spare::Kept(vec![0; self.pixels.len()]);
        }
        if let Spare::Kept(tops) = &mut self.spare
            && let Some(slots) = tops.get_mut(start..start.saturating_add(quads.len()))
        {
            for (slot, quad) in slots.iter_mut().zip(quads) {
                *slot = quad[3];
            }
        }
    }

    /// 画素の番号 `index` の上の 8 ビット。
    ///
    /// # 契約
    /// - 後: 覚えた値。覚えていなければ 0 @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_spare_painted)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ビットマップの外は 0)
    #[flux_rs::spec(fn(&Self, usize) -> u8)]
    pub(super) fn spare_of(&self, index: usize) -> u8 {
        match &self.spare {
            Spare::Zero => 0,
            Spare::Kept(tops) => tops.get(index).copied().unwrap_or(0),
        }
    }
}
