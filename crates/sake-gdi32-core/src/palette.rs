//! 論理パレットの計算: 頼まれた項目の範囲、色に最も近い項目、項目の書き換えと数の変更。
//!
//! 規則は Windows 実機の出力 (guest/palsys.golden) で確かめる。ゲストを読み書きするのは `sake-gdi32` の `palette` と `syspalette`。

use core::ops::{Range, RangeInclusive};

use sake_num::host_len;
use sake_raster::color::Rgb;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 色の一項目のバイト数 (PALETTEENTRY)。
const ENTRY_LEN: u32 = 4;
/// PC_RESERVED: AnimatePalette が書き換えてよい項目。
pub const PC_RESERVED: u32 = 0x0100_0000;
/// ResizePalette の項目の数の上限。
const MOST_ENTRIES: u32 = 1024;
/// 標準のパレットの、最も近い色に選ばれない項目 (画面が 8 ビットのときに替わりうる 4 色)。
const UNFIXED: RangeInclusive<u32> = 8..=11;

/// 頼まれた項目: `start` 番目から `count` 個。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 始めの番号。
    pub start: u32,
    /// 個数。
    pub count: u32,
}

/// `total` 項目のうち、頼まれた `asked` に当たる番号の範囲。
///
/// # 契約
/// - 後: `asked.start` から、`asked.count` 個か終わりまでの少ない方。始めが終わり以後なら空 @test(a_span_stays_inside_the_entries)
#[must_use]
pub fn span(asked: Asked, total: u32) -> Range<u32> {
    let shown = asked.count.min(total.saturating_sub(asked.start));
    asked.start..asked.start.saturating_add(shown)
}

/// `entries` 項目のバイト数。32 ビットに入らなければ `u32::MAX`。
///
/// # 契約
/// - 後: 一項目 4 バイトの合計 @test(an_entry_is_four_bytes)
#[must_use]
pub const fn byte_len(entries: u32) -> u32 {
    entries.saturating_mul(ENTRY_LEN)
}

/// 項目 `entries` のうち色 `wanted` に最も近いものの番号。`standard` は標準のパレットか。
///
/// # 契約
/// - 拒む: 選べる項目が無ければ `None`
/// - 後: 赤・緑・青の差の二乗の和が最も小さく、同じなら最も小さい番号 (項目の印は見ない)。標準のパレットでは 8 から 11 を選ばない @kani(gdi_nearest_entry) @test(sake::guests palsys::the_default_host_matches_windows)
#[must_use]
pub fn nearest_entry(entries: &[u32], wanted: Rgb, standard: bool) -> Option<u32> {
    let mut best = None;
    for (word, index) in entries.iter().zip(0u32..) {
        if standard && UNFIXED.contains(&index) {
            continue;
        }
        let [red, green, blue, _] = word.to_le_bytes();
        let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).saturating_mul(u32::from(a.abs_diff(b)));
        let distance = square(red, wanted.red).saturating_add(square(green, wanted.green)).saturating_add(square(blue, wanted.blue));
        if best.is_none_or(|(least, _)| distance < least) {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

/// 項目 `target` の `start` 番目からを、`words` の色に替える。
///
/// # 契約
/// - 後: PC_RESERVED の印のある項目だけが、対応する `words` の値になる @kani(gdi_palette_animated) @test(sake::guests palsys::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut [u32], usize, &[[u8; 4]]))]
pub fn animated(target: &mut [u32], start: usize, words: &[[u8; 4]]) {
    for (slot, word) in target.iter_mut().skip(start).zip(words) {
        if *slot & PC_RESERVED != 0 {
            *slot = u32::from_le_bytes(*word);
        }
    }
}

/// 論理パレットの項目 `entries` の数を `count` にする。
///
/// # 契約
/// - 後: 0 か上限を超える数なら変えずに偽。他は数を `count` にして、増えた項目を 0 にして真 @kani(gdi_palette_resized) @test(sake::guests palsys::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<u32>, u32) -> bool)]
pub fn resized(entries: &mut Vec<u32>, count: u32) -> bool {
    if count == 0 || count > MOST_ENTRIES {
        return false;
    }
    entries.resize(host_len(count), 0);
    true
}
