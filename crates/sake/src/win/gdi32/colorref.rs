//! COLORREF の種類: ビット 24 が立てば PALETTEINDEX、上の 16 ビットのうち 0x10FF のビットが全て立てば DIBINDEX、他は直の色。
//!
//! 上の 8 ビットの全ての値を Windows 実機で測った (guest/palsys.golden の *.kinds と guest/dcattr.golden の draw.kinds)。

use super::surface::Rgb;

/// COLORREF の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Named {
    /// 赤・緑・青をそのまま持つ。
    Direct(Rgb),
    /// DC の論理パレットの項目 (番号は下の 16 ビット)。
    Entry(u16),
    /// 転送先の色表の番号 (下の 16 ビット) と、下の 24 ビットを色と読んだもの。
    Table(u16, Rgb),
}

/// 黒。
pub(super) const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };

/// PALETTEINDEX のビット。
const PALETTE_BIT: u32 = 0x0100_0000;
/// DIBINDEX のビット。
const TABLE_BITS: u32 = 0x10FF_0000;

/// COLORREF `color` の種類を読む。
///
/// # 契約
/// - 後: ビット 24 が立てばパレットの番号、他で 0x10FF0000 のビットが全て立てば色表の番号、他は下の 24 ビットの色 @kani(gdi_colorref_kinds) @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 色はどの値でも (証明 gdi_colorref_kinds が全ての値を確かめる)
#[flux_rs::spec(fn(u32) -> Named)]
pub(super) const fn named(color: u32) -> Named {
    let [red, green, blue, _] = color.to_le_bytes();
    let index = u16::from_le_bytes([red, green]);
    if color & PALETTE_BIT != 0 {
        Named::Entry(index)
    } else if color & TABLE_BITS == TABLE_BITS {
        Named::Table(index, Rgb { red, green, blue })
    } else {
        Named::Direct(Rgb { red, green, blue })
    }
}

/// 論理パレットの項目 `entries` の `index` 番目の色 (終わりより後は黒)。
///
/// # 契約
/// - 後: 項目の赤・緑・青。無い番号は黒 @test(sake::guests palsys::the_default_host_matches_windows) @kani(gdi_colorref_drawn)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (無い番号は黒)
#[flux_rs::spec(fn(&[u32], u16) -> Rgb)]
pub(super) fn entry(entries: &[u32], index: u16) -> Rgb {
    let Some(word) = entries.get(usize::from(index)) else { return BLACK };
    let [red, green, blue, _] = word.to_le_bytes();
    Rgb { red, green, blue }
}

/// DC のブラシとペンの色 `color` で描く色。`entries` は DC の論理パレットの項目。
///
/// # 契約
/// - 後: 直の色はその色、PALETTEINDEX はパレットの項目の色 (無い番号は黒)、DIBINDEX は黒 (色表の無い転送先) @test(sake::guests dcattr::the_default_host_matches_windows) @kani(gdi_colorref_drawn)
/// - 変える: なし
///
/// 篩型で絞らない: 色はどの値でも (種類は `named` が全ての値を分ける)
#[flux_rs::spec(fn(u32, &[u32]) -> Rgb)]
pub(super) fn drawn(color: u32, entries: &[u32]) -> Rgb {
    match named(color) {
        Named::Direct(color) => color,
        Named::Entry(index) => entry(entries, index),
        Named::Table(..) => BLACK,
    }
}
