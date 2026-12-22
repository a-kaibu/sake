//! COLORREF の上の 8 ビットの種類: 直の色 (0 と PALETTERGB の 2)、PALETTEINDEX (1)、DIBINDEX (0x10FF)。
//!
//! 種類ごとの読み方は Windows 実機 (guest/palsys.golden と guest/dcattr.golden) で測った。

use super::surface::Rgb;

/// COLORREF の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Named {
    /// 赤・緑・青をそのまま持つ (上の 8 ビットが 0 か 2)。
    Direct(Rgb),
    /// DC の論理パレットの項目 (上の 8 ビットが 1、番号は下の 16 ビット)。
    Entry(u16),
    /// 転送先の色表の番号 (上の 16 ビットが 0x10FF) と、下の 24 ビットを色と読んだもの。
    Table(u16, Rgb),
    /// 他の種類 (黒として扱われる)。
    Other,
}

/// 黒。
pub(super) const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };

/// COLORREF `color` の種類を読む。
///
/// # 契約
/// - 後: 上の 8 ビットが 0 か 2 なら下の 24 ビットの色、1 ならパレットの番号、上の 16 ビットが 0x10FF なら色表の番号、他は `Other` @kani(gdi_colorref_kinds) @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 色はどの値でも (証明 gdi_colorref_kinds が全ての値を確かめる)
#[flux_rs::spec(fn(u32) -> Named)]
pub(super) const fn named(color: u32) -> Named {
    let [red, green, blue, kind] = color.to_le_bytes();
    let index = u16::from_le_bytes([red, green]);
    match (kind, blue) {
        (0 | 2, _) => Named::Direct(Rgb { red, green, blue }),
        (1, _) => Named::Entry(index),
        (0x10, 0xFF) => Named::Table(index, Rgb { red, green, blue }),
        _ => Named::Other,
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
/// - 後: 直の色はその色、PALETTEINDEX はパレットの項目の色 (無い番号は黒)、他は黒 @test(sake::guests dcattr::the_default_host_matches_windows) @kani(gdi_colorref_drawn)
/// - 変える: なし
///
/// 篩型で絞らない: 色はどの値でも (他の種類は黒)
#[flux_rs::spec(fn(u32, &[u32]) -> Rgb)]
pub(super) fn drawn(color: u32, entries: &[u32]) -> Rgb {
    match named(color) {
        Named::Direct(color) => color,
        Named::Entry(index) => entry(entries, index),
        Named::Table(..) | Named::Other => BLACK,
    }
}
