//! 装置のビットマップの画素の、色に使わない上の 8 ビット。

use sake_save::Save;
use super::surface::Rgb;
use super::{Device, Format};

/// 装置のビットマップの画素の、色に使わない上の 8 ビット。描画は 32 ビットの DIB と同じく画素の 32 ビットの全てを
/// 書く (Windows 実機 guest/ddbtops.golden)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Spare {
    /// 全て 0。
    #[save(1)]
    Zero,
    /// 画素ごとの値。
    #[save(2)]
    Kept(#[save(1)] Vec<u8>),
}

/// 色の並び `colors` と上の 8 ビットの並び `tops` (無ければ全て 0) を、32 ビットの値にして `out` の後ろに足す。
///
/// # 契約
/// - 後: 短い方の長さだけ、下から青・緑・赤・上の 8 ビット @kani(gdi_raws_round_trip)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[Rgb], Option<&[u8]>, &mut Vec<u32>))]
fn joined(colors: &[Rgb], tops: Option<&[u8]>, out: &mut Vec<u32>) {
    match tops {
        None => out.extend(colors.iter().map(|color| u32::from_le_bytes([color.blue, color.green, color.red, 0]))),
        Some(tops) => out.extend(colors.iter().zip(tops).map(|(color, top)| u32::from_le_bytes([color.blue, color.green, color.red, *top]))),
    }
}

/// 上の 8 ビットの並び `tops` を、32 ビットの値の並び `raws` の上の 8 ビットにする。
///
/// # 契約
/// - 後: 短い方の長さだけ書く @kani(gdi_raws_round_trip)
/// - 変える: tops
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut [u8], &[u32]))]
fn write_tops(tops: &mut [u8], raws: &[u32]) {
    for (slot, raw) in tops.iter_mut().zip(raws) {
        let [_, _, _, top] = raw.to_le_bytes();
        *slot = top;
    }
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

    /// 画素の範囲 `cells` の 32 ビットの値を順に `out` の後ろに足す。画素ごとに上の 8 ビットの場所を調べないので、画面の大きさの絵を
    /// 毎回写すゲームでも遅くならない。
    ///
    /// # 契約
    /// - 拒む: ビットマップの外の範囲なら `None`
    /// - 後: 画素ごとに、下から青・緑・赤と、覚えた上の 8 ビット (覚えていなければ 0) @kani(gdi_raws_round_trip) @test(sake::guests ddbtops::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 範囲はどの値でも (ビットマップの外は拒む)
    #[flux_rs::spec(fn(&Self, core::ops::Range<usize>, &mut Vec<u32>) -> Option<()>)]
    pub(super) fn raws(&self, cells: core::ops::Range<usize>, out: &mut Vec<u32>) -> Option<()> {
        let colors = self.pixels.get(cells.clone())?;
        let tops = match &self.spare {
            Spare::Zero => None,
            Spare::Kept(tops) => Some(tops.get(cells)?),
        };
        joined(colors, tops, out);
        Some(())
    }

    /// 全ての画素の 32 ビットの値。
    ///
    /// # 契約
    /// - 後: [`Device::raws`] の全ての画素の値 @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_screen_bits_spare)
    ///
    /// 篩型で絞らない: 整数を受け取らず、画素を並べるだけ
    pub(super) fn every_raw(&self) -> Vec<u32> {
        let mut raws = Vec::with_capacity(self.pixels.len());
        let tops = match &self.spare {
            Spare::Zero => None,
            Spare::Kept(tops) => Some(tops.as_slice()),
        };
        joined(&self.pixels, tops, &mut raws);
        raws
    }

    /// 32 ビットの形式の `start` 番目の画素からを、32 ビットの値の並び `raws` にする。
    ///
    /// # 契約
    /// - 拒む: ビットマップの外の画素があるか、32 ビットの形式でなければ `None`
    /// - 後: 画素の色と上の 8 ビットが `raws` の対応する値。他の画素は変えない @kani(gdi_raws_round_trip) @test(sake::guests ddbtops::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (ビットマップの外は拒む)
    #[flux_rs::spec(fn(&mut Self, usize, &[u32]) -> Option<()>)]
    pub(super) fn write_raws(&mut self, start: usize, raws: &[u32]) -> Option<()> {
        let cells = start..start.checked_add(raws.len())?;
        if self.format != Format::Screen || cells.end > self.pixels.len() {
            return None;
        }
        if self.spare == Spare::Zero && raws.iter().fold(0, |all, raw| all | raw) > 0x00FF_FFFF {
            self.spare = Spare::Kept(vec![0; self.pixels.len()]);
        }
        if let Spare::Kept(tops) = &mut self.spare
            && let Some(tops) = tops.get_mut(cells.clone())
        {
            write_tops(tops, raws);
        }
        if let Some(slots) = self.pixels.get_mut(cells) {
            for (slot, raw) in slots.iter_mut().zip(raws) {
                let [blue, green, red, _] = raw.to_le_bytes();
                *slot = Rgb { red, green, blue };
            }
        }
        Some(())
    }

    /// 画素の番号 `index` の上の 8 ビット。画素ごとに場所を調べて遅いので、試験と証明だけが使う (他は [`Device::raws`])。
    ///
    /// # 契約
    /// - 後: 覚えた値。覚えていなければ 0 @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_spare_painted)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ビットマップの外は 0)
    #[cfg(any(test, kani))]
    pub(super) fn spare_of(&self, index: usize) -> u8 {
        use sake_num::{Absent, OrAbsent};
        match &self.spare {
            Spare::Zero => 0,
            Spare::Kept(tops) => tops.get(index).copied().absent(Absent::PastEnd, 0),
        }
    }
}
