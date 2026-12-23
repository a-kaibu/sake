//! ゲストの渡した COLORREF と、描くときに求める色。
//!
//! ブラシ・ペン・DC の文字と背景の色は渡した値をそのまま覚え (GetObjectA・SetTextColor・SetBkColor が上の 8 ビットごと返す)、画素の色は
//! 描く先のパレットと色表が決まってから求める。規則は全て Windows 実機 (guest/palrgb.golden) で測った。

use super::palette::DEFAULT_ENTRIES;
use super::surface::{Quad, Rgb};
use crate::guest::host_len;
use crate::win::cases::Gdi32Case;

/// 上の 16 ビットがこの値の COLORREF は、描く先の DIB の色表の番号 (DIBINDEX)。
const DIB_INDEX: u32 = 0x10FF;
/// 上の 8 ビットのうち、論理パレットの番号 (PALETTEINDEX) の印。
const PALETTE_INDEX: u8 = 1;
/// PALETTEINDEX と PALETTERGB の両方の印。
const INDEX_AND_RGB: u8 = 3;
/// 黒。
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };

/// ゲストの渡した COLORREF。赤・緑・青は [`ColorRef::color`] だけで求める (上の 8 ビットの印を見ずに読めない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorRef(pub(super) u32);

/// COLORREF の上の 8 ビットの印の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 赤・緑・青そのもの (PALETTERGB も)。
    Rgb(Rgb),
    /// 選んだ論理パレットの番号。
    Palette(u16),
    /// 描く先の DIB の色表の番号。
    Table(u16),
}

impl ColorRef {
    /// 赤・緑・青の色の COLORREF。
    ///
    /// # 契約
    /// - 後: 上の 8 ビットが 0 の COLORREF @kani(gdi_colorref_kinds)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Rgb) -> ColorRef)]
    pub const fn of(color: Rgb) -> ColorRef {
        ColorRef(color.colorref())
    }

    /// ゲストへ返す値。
    ///
    /// # 契約
    /// - 後: 渡した値のまま @kani(gdi_colorref_kinds)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn word(self) -> u32 {
        self.0
    }

    /// 上の 8 ビットの印の意味。
    ///
    /// # 契約
    /// - 拒む: 測っていない印 (PALETTEINDEX の印と 0・PALETTERGB の他の印の組) なら [`Gdi32Case::PaletteColor`]
    /// - 後: 上の 16 ビットが 0x10FF なら色表の番号、上の 8 ビットが 1 か 3 ならパレットの番号 (下の 16 ビット。間の 8 ビットは見ない)、偶数なら赤・緑・青 @kani(gdi_colorref_kinds)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> Result<Kind, Gdi32Case>)]
    pub(super) const fn kind(self) -> Result<Kind, Gdi32Case> {
        let [red, green, blue, flags] = self.0.to_le_bytes();
        let index = u16::from_le_bytes([red, green]);
        if self.0 >> 16 == DIB_INDEX {
            return Ok(Kind::Table(index));
        }
        match flags {
            PALETTE_INDEX | INDEX_AND_RGB => Ok(Kind::Palette(index)),
            flags if flags & PALETTE_INDEX == 0 => Ok(Kind::Rgb(Rgb { red, green, blue })),
            _ => Err(Gdi32Case::PaletteColor),
        }
    }

    /// 描く色。`stock` は DC が標準のパレットを選んでいるか、`table` は描く先の DIB の色表 (色表の無い形式は空)。
    ///
    /// # 契約
    /// - 拒む: 測っていない印、標準でないパレットを選んだ DC の PALETTEINDEX、両方の印と標準のパレットの中の番号、色表の外の DIBINDEX は `Err`
    /// - 後: 赤・緑・青の印はその色、PALETTEINDEX は標準のパレットの項目の色で外なら黒、DIBINDEX は色表の色で色表の無い形式なら黒 @test(sake::guests palrgb::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, bool, &[Quad]) -> Result<Rgb, Gdi32Case>)]
    pub(super) fn color(self, stock: bool, table: &[Quad]) -> Result<Rgb, Gdi32Case> {
        match self.kind()? {
            Kind::Rgb(color) => Ok(color),
            Kind::Palette(_) if !stock => Err(Gdi32Case::PaletteIndexSelectedPalette),
            Kind::Palette(index) => match DEFAULT_ENTRIES.get(host_len(u32::from(index))) {
                Some(_) if self.0 >> 24 == u32::from(INDEX_AND_RGB) => Err(Gdi32Case::PaletteColor),
                Some(entry) => {
                    let [red, green, blue, _] = entry.to_le_bytes();
                    Ok(Rgb { red, green, blue })
                }
                None => Ok(BLACK),
            },
            Kind::Table(_) if table.is_empty() => Ok(BLACK),
            Kind::Table(index) => table.get(host_len(u32::from(index))).map(|quad| quad.rgb()).ok_or(Gdi32Case::PixelOutsideColorTable),
        }
    }
}
