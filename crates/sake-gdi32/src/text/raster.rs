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

use sake_num::{Absent, OrAbsent};
use sake_gdi32_core::{fnt::{self, Fnt}, letters::Corner};
use sake_save::Save;
use sake_win16::ne::{Id, parse as parse_module};

use super::encoding::{Unit, units};
use super::sysface::FontFile;
use super::system::{SHIFTJIS_CHARSET, named};

pub(super) use sake_gdi32_core::fnt::Letter;
use sake::end::{End, Unsupported};
use sake::run::{CodePage, MachineFont};
use crate::cases::Gdi32Case;
use crate::{Gdi, Hgdi};
use sake::win::gui::is_raster;
use sake::win::kernel32::codepage::cp932::is_lead;
use sake_kernel32_core::codepage::drawn_japanese;
use sake::win::kernel32::codepage::wide;

/// 資源の種類 RT_FONT。
const FONT: u16 = 8;
/// ANSI_CHARSET。
const ANSI_CHARSET: u8 = 0;
/// OEM_CHARSET。
const OEM_CHARSET: u8 = 255;
/// 点の文字の標準のフォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StockRaster {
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
    const fn index(self) -> u32 {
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
pub(crate) struct Raster {
    /// 書体の名前。
    pub(super) face: Vec<u8>,
    /// TEXTMETRICA の 11 個の LONG。
    pub(super) longs: [i64; 11],
    /// TEXTMETRICA の後ろの 9 バイト (最初・最後・既定・区切りの字、斜体、下線、打ち消し線、ピッチと族、文字集合)。
    pub(super) tail: [u8; 9],
    /// 最初の字から最後の字まで。
    letters: Vec<Letter>,
}

/// 文字列の中の一つの字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cell<'a> {
    /// フォントが自分で持つ字。
    Own(&'a Letter),
    /// つないだ MS ゴシックから描く、2 バイトの字。
    Linked(u16),
    /// Windows がつないだ別のフォントから描く、幅だけの分かる字。
    Elsewhere,
    /// 幅も点も無い字。
    Nothing,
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
pub(super) fn linked(files: &[FontFile], code: u16, ascent: i64) -> Option<Vec<(i64, i64)>> {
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
    fn letter(&self, byte: u8) -> Option<&Letter> {
        let [first, _, default, ..] = self.tail;
        let own = |byte: u8| self.letters.get(fnt::Slot { first, byte }.index()?);
        own(byte).or_else(|| own(default))
    }

    /// 1 バイトの字 `byte`。
    ///
    /// # 契約
    /// - 拒む: Windows が測っていない別のフォントから描く字のうち、表に無い制御文字なら `ControlCharacter`
    /// - 後: 表の字。日本語のフォントの、既定の字の 0x80 は [`Cell::Elsewhere`] @test(sake::guests japan::gditext::the_japanese_host_matches_windows)。西欧の文字集合の 1252 に文字の無いバイトは幅の無い字 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    fn single(&self, byte: u8) -> Result<Cell<'_>, Gdi32Case> {
        let [first, _, default, .., charset] = self.tail;
        if byte.is_ascii_control() && byte < first && charset != OEM_CHARSET {
            return Err(Gdi32Case::ControlCharacter);
        }
        if self.doubles() && byte == 0x80 && default == byte {
            return Ok(Cell::Elsewhere);
        }
        if charset == ANSI_CHARSET && matches!(byte, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
            return Ok(Cell::Nothing);
        }
        self.letter(byte).map(Cell::Own).ok_or(Gdi32Case::UnmeasuredCharacter)
    }

    /// TEXTMETRICW の最初・最後・既定・区切りの字。
    ///
    /// # 契約
    /// - 拒む: `code_page` で変換できなければ `None`
    /// - 後: TEXTMETRICA の字を UTF-16 にしたもの。最後の字は、日本語の文字集合なら 0xFFFF、他は表の字の中の一番大きいもの @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    pub(super) fn wide_chars(&self, code_page: CodePage) -> Option<[u16; 4]> {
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
    pub(super) const fn doubles(&self) -> bool {
        let [.., charset] = self.tail;
        charset == SHIFTJIS_CHARSET
    }

    /// 1252 の SYSTEM_FONT か。
    ///
    /// # 契約
    /// - 後: 西欧の文字集合で、書体の名前が System なら真 @test(sake::guests westfont::the_default_host_matches_windows)
    pub(super) fn is_western_system(&self) -> bool {
        let [.., charset] = self.tail;
        charset == ANSI_CHARSET && self.face == b"System"
    }

    /// 長さを測る文字列 `text` の、字ごとの (送り幅、バイト数)。`apart` は文字の間隔が 0 でないか。
    ///
    /// # 契約
    /// - 拒む: [`cells`](Self::cells) の拒む字。1252 の SYSTEM_FONT で間隔が 0 でなければ拒まない
    /// - 後: 1252 の SYSTEM_FONT で間隔が 0 でなければ、全てのバイトの表の幅。他は [`Cell::step`] @test(sake::guests westfont::the_default_host_matches_windows) @test(sake::guests stockfont::the_default_host_matches_windows)
    pub(super) fn steps(&self, text: &[u8], apart: bool) -> Result<Vec<(i64, usize)>, Gdi32Case> {
        if apart && self.is_western_system() {
            return text.iter().map(|byte| Ok((i64::from(self.letter(*byte).ok_or(Gdi32Case::UnmeasuredCharacter)?.width), 1))).collect();
        }
        Ok(self.cells(text)?.into_iter().map(|(cell, bytes)| (cell.step(), bytes)).collect())
    }

    /// 長さを測る UTF-16 の文字列の単位 `unit` の送り幅。`apart` は文字の間隔が 0 でないか。
    ///
    /// # 契約
    /// - 拒む: 1252 の SYSTEM_FONT の他は `UnmeasuredSystemFont`、255 より先の単位と、間隔が 0 のときのフォントに無い単位 (0x00-0x1F・0x80-0x9F) は `UnmeasuredCharacter`
    /// - 後: 同じ番号のバイトの表の幅 @test(sake::guests westfont::the_default_host_matches_windows)
    pub(super) fn unit_step(&self, unit: u16, apart: bool) -> Result<i64, Gdi32Case> {
        if !self.is_western_system() {
            return Err(Gdi32Case::UnmeasuredSystemFont);
        }
        let byte = u8::try_from(unit).ok().filter(|byte| apart || matches!(byte, 0x20..=0x7F | 0xA0..=0xFF)).ok_or(Gdi32Case::UnmeasuredCharacter)?;
        self.letter(byte).map(|letter| i64::from(letter.width)).ok_or(Gdi32Case::UnmeasuredCharacter)
    }

    /// GetCharWidth32W の答える、UTF-16 の単位 `unit` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無いか、1252 の SYSTEM_FONT の他の 0x20 から 0x7E の外の単位なら `None`
    /// - 後: 255 までは同じ番号のバイトの字、先は既定の字の表の幅 @test(sake::guests westfont::the_default_host_matches_windows) @test(sake::guests stockfont::the_default_host_matches_windows)
    pub(super) fn unit_width(&self, unit: u16) -> Option<u16> {
        let [_, _, default, ..] = self.tail;
        let known = self.is_western_system() || matches!(unit, 0x20..=0x7E);
        let byte = match unit.to_le_bytes() {
            [byte, 0] => byte,
            _ => default,
        };
        self.letter(byte).filter(|_| known).map(|letter| letter.width)
    }

    /// 文字集合の番号 `code` (0xFF を超えれば 2 バイトの字) の、GetCharWidth32A の答える送り幅。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: 表の字の幅。日本語のフォントの表に無い 0 と 0x0D は 0、2 バイトの字は [`LINKED`] @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    pub(super) fn code_step(&self, code: u32) -> Option<u16> {
        let [first, ..] = self.tail;
        match u8::try_from(code) {
            Ok(byte @ (0 | 0x0D)) if self.doubles() && byte < first => Some(0),
            Ok(byte) => self.letter(byte).map(|letter| letter.width),
            Err(_) => Some(LINKED),
        }
    }

    /// 文字列 `text` の字。日本語の文字集合のフォントなら 932 の先のバイトと続くバイトの対を一つの字にする。
    ///
    /// # 契約
    /// - 拒む: [`single`](Self::single) の拒む字なら、その場合
    /// - 後: 字ごとの (字、バイト数) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    pub(super) fn cells(&self, text: &[u8]) -> Result<Vec<(Cell<'_>, usize)>, Gdi32Case> {
        if !self.doubles() {
            return text.iter().map(|byte| Ok((self.single(*byte)?, 1))).collect();
        }
        let cell = |unit: Unit| match unit.trail() {
            Some(trail) => {
                let units = drawn_japanese(&[unit.first(), trail]).absent_default(Absent::NotFound);
                let [code] = units[..] else { return Err(Gdi32Case::UnmeasuredCharacter) };
                Ok((Cell::Linked(code), 2))
            }
            None if is_lead(unit.first()) => Ok((Cell::Linked(KATAKANA_MIDDLE_DOT), 1)),
            None => Ok((self.single(unit.first())?, 1)),
        };
        let mut units = units(text);
        core::iter::from_fn(|| units.read()).map(cell).collect()
    }
}

impl Cell<'_> {
    /// 送り幅。
    ///
    /// # 契約
    /// - 後: 自分の字は表の幅、つないだフォントの字は [`LINKED`]、0x80 は [`ELSEWHERE`]、他は 0 @test(sake::guests japan::gditext::the_japanese_host_matches_windows) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    pub(super) fn step(self) -> i64 {
        match self {
            Cell::Own(letter) => i64::from(letter.width),
            Cell::Linked(_) => i64::from(LINKED),
            Cell::Elsewhere => i64::from(ELSEWHERE),
            Cell::Nothing => 0,
        }
    }
}

/// 標準のフォントごとの、点の文字のフォント (添えたファイルに無ければ `None`)。
#[derive(Debug, Default, Save)]
pub(crate) struct Rasters([Option<Raster>; 3]);

impl Rasters {
    /// 添えた機械のフォント `fonts` から、`code_page` の Windows が標準のフォントに使うものを読む。
    ///
    /// # 契約
    /// - 拒む: 読めない .fon があれば `Unsupported::MachineFont` (ファイルの名前) @test(the_fonts_of_the_code_page_are_loaded)
    /// - 後: [`StockRaster::file`] の名前 (大文字と小文字は区別しない) のファイルのフォント @test(the_fonts_of_the_code_page_are_loaded)
    pub(crate) fn load(fonts: &[MachineFont<'_>], code_page: CodePage) -> Result<Rasters, End> {
        let mut found = Rasters::default();
        for font in fonts.iter().filter(|font| is_raster(font)) {
            let raster = Raster::parse(font.bytes).ok_or_else(|| End::Unsupported(Unsupported::MachineFont(font.name.to_owned())))?;
            let used = StockRaster::ALL.iter().zip(&mut found.0).find(|(stock, _)| stock.file(code_page).eq_ignore_ascii_case(font.name));
            if let Some((_, place)) = used {
                *place = Some(raster);
            }
        }
        Ok(found)
    }
}

/// DC `dc` に選んだ標準のフォントの、点の文字のフォント。
///
/// # 契約
/// - 拒む: DC でないハンドルか、点の文字の標準のフォントを選んでいないか、そのファイルを添えていなければ `None`
/// - 後: 選んでいる標準のフォントのファイルのフォント @test(sake::guests stockfont::the_default_host_matches_windows)
pub(super) fn raster_of(gdi: &Gdi, dc: super::TextDc) -> Option<&Raster> {
    let font = gdi.dc_ref(Hgdi(dc.handle()))?.font.handle();
    let chosen = StockRaster::ALL.iter().zip(&gdi.rasters.0).find(|(stock, _)| gdi.stock(stock.index()) == Some(font));
    chosen.and_then(|(_, raster)| raster.as_ref())
}

#[cfg(test)]
mod tests;
