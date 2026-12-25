//! ゲストの渡した COLORREF と、描くときに求める色。
//!
//! ブラシ・ペン・DC の文字と背景の色は渡した値をそのまま覚え (GetObjectA・SetTextColor・SetBkColor が上の 8 ビットごと返す)、画素の色は
//! 描く先のパレットと色表が決まってから求める。上の 8 ビットの全ての値を Windows 実機で測った (guest/palsys.golden の *.kinds、
//! guest/dcattr.golden の draw.kinds、guest/palrgb.golden)。

use sake_save::Save;
use sake_raster::color::{Quad, Rgb};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 論理パレットの番号 (PALETTEINDEX) のビット。
const PALETTE_BIT: u32 = 0x0100_0000;
/// 描く先の DIB の色表の番号 (DIBINDEX) のビット。全て立つときだけ番号になる。
const TABLE_BITS: u32 = 0x10FF_0000;
/// 黒。
pub const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };

/// ゲストの渡した COLORREF。赤・緑・青は [`ColorRef::color`] か [`ColorRef::kind`] だけで求める (上の 8 ビットの印を見ずに読めない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct ColorRef(u32);

/// COLORREF の上の 16 ビットの印の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 赤・緑・青そのもの (PALETTERGB も)。
    Rgb(Rgb),
    /// DC の選んだ論理パレットの番号。
    Palette(u16),
    /// 描く先の DIB の色表の番号と、下の 24 ビットを色と読んだもの。
    Table(u16, Rgb),
}

/// DIBINDEX の番号が色表の外。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutsideTable;

/// 論理パレットの項目 `entries` の `index` 番目の色 (終わりより後は黒)。
///
/// # 契約
/// - 後: 項目の赤・緑・青。無い番号は黒 @test(sake::guests palsys::the_default_host_matches_windows) @kani(gdi_colorref_drawn)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (無い番号は黒)
#[must_use]
pub fn entry(entries: &[u32], index: u16) -> Rgb {
    let Some(word) = entries.get(usize::from(index)) else { return BLACK };
    let [red, green, blue, _] = word.to_le_bytes();
    Rgb { red, green, blue }
}

impl ColorRef {
    /// ゲストの渡した値 `word` の COLORREF。
    #[must_use]
    pub const fn new(word: u32) -> ColorRef {
        ColorRef(word)
    }

    /// ゲストの値を書き換える先 (SetBkColor・SetTextColor・SetDCBrushColor・SetDCPenColor が覚える値)。
    pub const fn word_mut(&mut self) -> &mut u32 {
        &mut self.0
    }

    /// 赤・緑・青の色の COLORREF。
    ///
    /// # 契約
    /// - 後: 上の 8 ビットが 0 の COLORREF @kani(gdi_colorref_kinds)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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
    pub const fn word(self) -> u32 {
        self.0
    }

    /// 上の 16 ビットの印の意味。
    ///
    /// # 契約
    /// - 後: ビット 24 が立てばパレットの番号、他で 0x10FF0000 のビットが全て立てば色表の番号、他は下の 24 ビットの色 @kani(gdi_colorref_kinds) @test(sake::guests palsys::the_default_host_matches_windows) @test(sake::guests palrgb::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色はどの値でも (証明 gdi_colorref_kinds が全ての値を確かめる)
    #[must_use]
    pub const fn kind(self) -> Kind {
        let [red, green, blue, _] = self.0.to_le_bytes();
        let index = u16::from_le_bytes([red, green]);
        if self.0 & PALETTE_BIT != 0 {
            Kind::Palette(index)
        } else if self.0 & TABLE_BITS == TABLE_BITS {
            Kind::Table(index, Rgb { red, green, blue })
        } else {
            Kind::Rgb(Rgb { red, green, blue })
        }
    }

    /// 赤・緑・青の印の色。
    ///
    /// # 契約
    /// - 拒む: 番号の色 (パレットと色表) は `None`
    /// - 後: その色 @kani(gdi_colorref_kinds)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> Option<Rgb>)]
    #[must_use]
    pub const fn plain(self) -> Option<Rgb> {
        match self.kind() {
            Kind::Rgb(color) => Some(color),
            Kind::Palette(_) | Kind::Table(..) => None,
        }
    }

    /// 描く色。`entries` は DC の論理パレットの項目、`table` は描く先の DIB の色表 (色表の無い形式は空)。
    ///
    /// # 契約
    /// - 拒む: 色表の外の DIBINDEX は [`OutsideTable`]
    /// - 後: 赤・緑・青の印はその色、PALETTEINDEX はパレットの項目の色で外なら黒、DIBINDEX は色表の色で色表の無い形式なら黒 @kani(gdi_colorref_drawn) @test(sake::guests palrgb::the_default_host_matches_windows) @test(sake::guests dcattr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn color(self, entries: &[u32], table: &[Quad]) -> Result<Rgb, OutsideTable> {
        match self.kind() {
            Kind::Rgb(color) => Ok(color),
            Kind::Palette(index) => Ok(entry(entries, index)),
            Kind::Table(..) if table.is_empty() => Ok(BLACK),
            Kind::Table(index, _) => table.get(usize::from(index)).map(|quad| quad.rgb()).ok_or(OutsideTable),
        }
    }
}
