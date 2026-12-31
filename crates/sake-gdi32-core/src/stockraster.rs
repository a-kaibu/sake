//! 点の文字のフォント (C:\Windows\Fonts の .fon)。標準のフォントの OEM_FIXED_FONT・SYSTEM_FONT・SYSTEM_FIXED_FONT の字を読む。
//!
//! .fon は 16 ビットの Windows の実行ファイル (NE) で、RT_FONT の資源が一つの大きさのフォント (FNT)。形は Microsoft の「Font-File Format」
//! (Windows 3.x の版 0x200) に従う: 118 バイトの見出し、文字ごとの幅と像の位置の表、像。像は 8 画素の幅の列ごとに、上の行から並ぶ。
//!
//! Windows 実機 (guest/stockfont.golden と日本語版の guest/stockfont.ja-golden) で測った、フォントの持たない字の決まり:
//!
//! - 日本語の文字集合のフォントは、2 バイトの字を、つないだ MS ゴシックの 16 画素の像で、上の高さを揃えて幅 16 に描く。字の無い組と、続くバイトの
//!   無い先のバイトは U+30FB。
//! - 1252 に文字の無いバイト (0x81・0x8D・0x8F・0x90・0x9D) は、描くと幅も点も無いが、GetCharWidth32A は表の幅を答える。
//! - 日本語の SYSTEM_FONT と SYSTEM_FIXED_FONT の 0 と 0x0D は、GetCharWidth32A も 0。
//! - 1252 の SYSTEM_FONT は、文字の間隔が 0 でなければ、フォントの持たない字も表の幅で測る。0 なら、つないだ別のフォントの字で測る。
//!   UTF-16 の単位は 255 までが同じ番号のバイトの字で、先は既定の字 (guest/westfont.golden)。

use sake_font::sysface::FontFile;
use sake_kernel32_core::codepage::cp932::is_lead;
use sake_kernel32_core::codepage::{CodePage, drawn_japanese, wide};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_win16::ne::{Id, parse as parse_module};

use crate::cases::Gdi32Case;
use crate::fnt::{self, Fnt};
use crate::letters::Corner;
use crate::typeface::encoding::{Unit, units};
use crate::typeface::system::{SHIFTJIS_CHARSET, named};

pub use self::cells::Cell;
pub use crate::fnt::Letter;

/// 資源の種類 RT_FONT。
const FONT: u16 = 8;
/// ANSI_CHARSET。
const ANSI_CHARSET: u8 = 0;
/// OEM_CHARSET。
const OEM_CHARSET: u8 = 255;
/// 点の文字の標準のフォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StockRaster {
    /// OEM_FIXED_FONT。
    Oem,
    /// SYSTEM_FONT。
    System,
    /// SYSTEM_FIXED_FONT。
    Fixed,
}

impl StockRaster {
    /// 全て。
    const ALL: [StockRaster; 3] = [StockRaster::Oem, StockRaster::System, StockRaster::Fixed];

    /// GetStockObject の番号。
    ///
    /// # 契約
    /// - 後: OEM_FIXED_FONT 10・SYSTEM_FONT 13・SYSTEM_FIXED_FONT 16 @test(sake::guests stockfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            StockRaster::Oem => 10,
            StockRaster::System => 13,
            StockRaster::Fixed => 16,
        }
    }

    /// 96 dpi の画面の `code_page` の Windows が使うファイル (HKLM\SYSTEM\CurrentControlSet\Hardware Profiles の Software\Fonts の値)。
    ///
    /// # 契約
    /// - 後: 日本語版は vga932・jvgasys・jvgafix、西欧の版は vgaoem・vgasys・vgafix @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    const fn file(self, code_page: CodePage) -> &'static str {
        match (code_page, self) {
            (CodePage::Japanese, StockRaster::Oem) => "vga932.fon",
            (CodePage::Japanese, StockRaster::System) => "jvgasys.fon",
            (CodePage::Japanese, StockRaster::Fixed) => "jvgafix.fon",
            (CodePage::Western, StockRaster::Oem) => "vgaoem.fon",
            (CodePage::Western, StockRaster::System) => "vgasys.fon",
            (CodePage::Western, StockRaster::Fixed) => "vgafix.fon",
        }
    }
}

/// 点の文字のフォント一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Raster {
    /// 書体の名前。
    pub face: Vec<u8>,
    /// TEXTMETRICA の 11 個の LONG。
    pub longs: [i64; 11],
    /// TEXTMETRICA の後ろの 9 バイト (最初・最後・既定・区切りの字、斜体、下線、打ち消し線、ピッチと族、文字集合)。
    pub tail: [u8; 9],
    /// 最初の字から最後の字まで。
    letters: Vec<Letter>,
}

/// つないだ MS ゴシックの字の大きさ (画素) と送り幅。
const LINKED: u16 = 16;
/// 日本語のフォントの 0x80 を、Windows がつないだ別のフォントから描くときの送り幅 (日本語版 Windows の実機 guest/gditext.ja-golden)。
const ELSEWHERE: u16 = 5;

/// 日本語の文字の無いバイトの代わりの字 (U+30FB)。
const KATAKANA_MIDDLE_DOT: u16 = 0x30FB;

/// GDI が 932 の 0xA0 に当てる私用の字。
const NO_BREAK_SPACE_932: u16 = 0xF8F0;

/// つないだ MS ゴシックの字 `code` の灯った点の (左からの列, 上からの行)。`ascent` は行の上の高さ。
///
/// # 契約
/// - 拒む: MS ゴシックを添えていないか、その面に像の無い字 (Windows は次につないだフォントから描く) なら `None`
/// - 後: 16 画素の像の点 @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
#[must_use]
pub fn linked(files: &[FontFile], code: u16, ascent: i64) -> Option<Vec<(i64, i64)>> {
    let name: Vec<u16> = "MS GOTHIC".encode_utf16().collect();
    let (file, face) = named(files, &name)?;
    let font = files.get(file)?;
    let face = font.faces.get(face)?;
    let at = face.cmap.binary_search_by_key(&u32::from(code), |(code, _)| *code).ok()?;
    let (_, glyph) = face.cmap.get(at)?;
    let dots = font.strikes.get(face.bitmaps?)?.dots(u32::from(LINKED), *glyph).ok()?;
    let top = fnt::top_row(ascent, Corner { left: dots.left, top: dots.top })?;
    let mut lit = Vec::new();
    for (y, row) in (top..).zip(0..dots.height) {
        for (x, column) in (i64::from(dots.left)..).zip(0..dots.width) {
            if dots.lit(sake_font::strike::Dot { x: column, y: row }) {
                lit.push((x, y));
            }
        }
    }
    Some(lit)
}

impl Raster {
    /// .fon のファイル `file` の、一つだけの大きさのフォントを読む。
    ///
    /// # 契約
    /// - 拒む: NE でないか、RT_FONT の資源が一つでないか、点の文字でないか、版が違うか、切れていれば `None`
    /// - 後: 見出しの寸法と、最初から最後までの字 @test(the_stock_raster_files_are_read) @test(sake::guests stockfont::the_default_host_matches_windows)
    fn parse(file: &[u8]) -> Option<Raster> {
        let module = parse_module(file).ok()?;
        let mut fonts = module.resources.iter().filter(|resource| resource.kind == Id::Number(FONT));
        let (Some(font), None) = (fonts.next(), fonts.next()) else { return None };
        let Fnt { face, longs, tail, letters } = fnt::parse(file.get(font.start..).and_then(|rest| rest.get(..font.len))?)?;
        Some(Raster { face, longs, tail, letters })
    }

    /// バイト `byte` の表の字。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: 最初から最後までの字はその字、他は既定の字 @test(sake::guests stockfont::the_default_host_matches_windows)
    pub(super) fn letter(&self, byte: u8) -> Option<&Letter> {
        let [first, _, default, ..] = self.tail;
        let own = |byte: u8| self.letters.get(fnt::Slot { first, byte }.index()?);
        own(byte).or_else(|| own(default))
    }

    /// TEXTMETRICW の最初・最後・既定・区切りの字。
    ///
    /// # 契約
    /// - 拒む: `code_page` で変換できなければ `None`
    /// - 後: TEXTMETRICA の字を UTF-16 にしたもの。最後の字は、日本語の文字集合なら 0xFFFF、他は表の字の中の一番大きいもの @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    #[must_use]
    pub fn wide_chars(&self, code_page: CodePage) -> Option<[u16; 4]> {
        let [first, last, default, space, ..] = self.tail;
        let unit = |byte: u8| match (self.doubles(), byte) {
            (true, 0xA0) => Some(NO_BREAK_SPACE_932),
            (_, byte) => wide(&[byte], code_page)?.first().copied(),
        };
        let greatest = if self.doubles() { 0xFFFF } else { (first..=last).map(unit).max()?? };
        Some([unit(first)?, greatest, unit(default)?, unit(space)?])
    }

    /// 932 の 2 バイトの字を持つ文字集合か。
    ///
    /// # 契約
    /// - 後: 文字集合が SHIFTJIS_CHARSET なら真 @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    #[must_use]
    pub const fn doubles(&self) -> bool {
        let [.., charset] = self.tail;
        charset == SHIFTJIS_CHARSET
    }

    /// 1252 の SYSTEM_FONT か。
    ///
    /// # 契約
    /// - 後: 西欧の文字集合で、書体の名前が System なら真 @test(sake::guests westfont::the_default_host_matches_windows)
    #[must_use]
    pub fn is_western_system(&self) -> bool {
        let [.., charset] = self.tail;
        charset == ANSI_CHARSET && self.face == b"System"
    }
}

/// 標準のフォントごとの、点の文字のフォント (添えたファイルに無ければ `None`)。
#[derive(Debug, Default, Save)]
pub struct Rasters([Option<Raster>; 3]);

impl Rasters {
    /// 添えた点の文字のファイル (名前と中身) `fonts` から、`code_page` の Windows が標準のフォントに使うものを読む。
    ///
    /// # 契約
    /// - 拒む: 読めない .fon があれば、そのファイルの名前 @test(the_fonts_of_the_code_page_are_loaded)
    /// - 後: [`StockRaster::file`] の名前 (大文字と小文字は区別しない) のファイルのフォント @test(the_fonts_of_the_code_page_are_loaded)
    pub fn load<'a>(fonts: impl Iterator<Item = (&'a str, &'a [u8])>, code_page: CodePage) -> Result<Rasters, &'a str> {
        let mut found = Rasters::default();
        for (name, bytes) in fonts {
            let raster = Raster::parse(bytes).ok_or(name)?;
            let used = StockRaster::ALL.iter().zip(&mut found.0).find(|(stock, _)| stock.file(code_page).eq_ignore_ascii_case(name));
            if let Some((_, place)) = used {
                *place = Some(raster);
            }
        }
        Ok(found)
    }

    /// 標準のフォントごとの、添えたファイルのフォント。
    pub fn found(&self) -> impl Iterator<Item = (StockRaster, &Raster)> {
        StockRaster::ALL.into_iter().zip(&self.0).filter_map(|(stock, raster)| Some((stock, raster.as_ref()?)))
    }
}

mod cells;
#[cfg(test)]
mod tests;
