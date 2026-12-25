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

use sake_save::Save;
use sake_win16::ne::{Id, parse as parse_module};

use super::encoding::{Unit, units};
use super::sysface::FontFile;
use super::system::{SHIFTJIS_CHARSET, named};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::cases::Gdi32Case;
use crate::win::gdi32::{Gdi, Hgdi};
use crate::win::kernel32::codepage::cp932::is_lead;
use crate::win::kernel32::codepage::{drawn_japanese, wide};

/// 資源の種類 RT_FONT。
const FONT: u16 = 8;
/// 読む FNT の版 (Windows 2.x と 3.x の点の文字)。
const VERSION: u16 = 0x200;
/// 文字の表の始まり。
const TABLE: usize = 118;
/// 文字の表の一行のバイト数 (幅と像の位置)。
const ROW: usize = 4;

/// ANSI_CHARSET。
const ANSI_CHARSET: u8 = 0;
/// OEM_CHARSET。
const OEM_CHARSET: u8 = 255;
/// 像の列の幅 (画素)。
const COLUMN: usize = 8;

/// 点の文字の標準のフォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum StockRaster {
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
    ///
    /// 篩型で絞らない: 整数を受け取らない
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
    /// - 後: 日本語版は vga932・jvgasys・jvgafix、西欧の版は vgaoem・vgasys・vgafix @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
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

/// 一つの字。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Letter {
    /// 送り幅。
    #[save(1)]
    width: u16,
    /// 灯す点の (左からの列, 上からの行)。
    #[save(2)]
    pub(super) lit: Vec<(i64, i64)>,
}

/// 点の文字のフォント一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Raster {
    /// 書体の名前。
    #[save(1)]
    pub(super) face: Vec<u8>,
    /// TEXTMETRICA の 11 個の LONG。
    #[save(2)]
    pub(super) longs: [i64; 11],
    /// TEXTMETRICA の後ろの 9 バイト (最初・最後・既定・区切りの字、斜体、下線、打ち消し線、ピッチと族、文字集合)。
    #[save(3)]
    pub(super) tail: [u8; 9],
    /// 最初の字から最後の字まで。
    #[save(4)]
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
/// - 後: 16 画素の像の点 @test(sake::guests stockfont_matches_japanese_windows)
///
/// 篩型で絞らない: 字と高さはどの値でも (表を引いて足すだけ)
pub(super) fn linked(files: &[FontFile], code: u16, ascent: i64) -> Option<Vec<(i64, i64)>> {
    let name: Vec<u16> = "MS GOTHIC".encode_utf16().collect();
    let (file, face) = named(files, &name)?;
    let font = files.get(file)?;
    let face = font.faces.get(face)?;
    let at = face.cmap.binary_search_by_key(&u32::from(code), |(code, _)| *code).ok()?;
    let (_, glyph) = face.cmap.get(at)?;
    let dots = font.strikes.get(face.bitmaps?)?.dots(u32::from(LINKED), *glyph).ok()?;
    let top = ascent.checked_sub(i64::from(dots.top))?;
    let mut lit = Vec::new();
    for (y, row) in (top..).zip(0..dots.height) {
        for (x, column) in (i64::from(dots.left)..).zip(0..dots.width) {
            if dots.lit(column, row) {
                lit.push((x, y));
            }
        }
    }
    Some(lit)
}

/// FNT の見出しの欄を読むもの。
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    /// 位置 `at` の 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 資源の外なら `None`
    /// - 後: そのバイト @test(the_stock_raster_files_are_read)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    fn byte(&self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }

    /// 位置 `at` からの 2 バイト (リトルエンディアン)。
    ///
    /// # 契約
    /// - 拒む: 資源の外なら `None`
    /// - 後: その値 @test(the_stock_raster_files_are_read)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    fn word(&self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte(at)?, self.byte(at.checked_add(1)?)?]))
    }

    /// 位置 `at` からの 4 バイト (リトルエンディアン) の番地。
    ///
    /// # 契約
    /// - 拒む: 資源の外なら `None`
    /// - 後: その値 @test(the_stock_raster_files_are_read)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    fn place(&self, at: usize) -> Option<usize> {
        let (low, high) = (self.word(at)?, self.word(at.checked_add(2)?)?);
        usize::try_from(u32::from(high) << 16 | u32::from(low)).ok()
    }

    /// 文字の表の `row` 行目の字。像の高さは `height`。
    ///
    /// # 契約
    /// - 拒む: 表か像が資源の外なら `None`
    /// - 後: 幅と、その幅の中の灯った点 @test(the_stock_raster_files_are_read) @test(sake::guests stockfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 行と高さはどの値でも (外は `None`)
    fn letter(&self, row: usize, height: u16) -> Option<Letter> {
        let entry = row.checked_mul(ROW)?.checked_add(TABLE)?;
        let (width, start) = (self.word(entry)?, usize::from(self.word(entry.checked_add(2)?)?));
        let mut lit = Vec::new();
        for column in 0..width {
            let (strip, bit) = (usize::from(column).checked_div(COLUMN)?, column % 8);
            let top = strip.checked_mul(usize::from(height))?.checked_add(start)?;
            for line in 0..height {
                if self.byte(top.checked_add(usize::from(line))?)? & 0x80 >> bit != 0 {
                    lit.push((i64::from(column), i64::from(line)));
                }
            }
        }
        Some(Letter { width, lit })
    }
}

impl Raster {
    /// .fon のファイル `file` の、一つだけの大きさのフォントを読む。
    ///
    /// # 契約
    /// - 拒む: NE でないか、RT_FONT の資源が一つでないか、点の文字でないか、版が違うか、切れていれば `None`
    /// - 後: 見出しの寸法と、最初から最後までの字 @test(the_stock_raster_files_are_read) @test(sake::guests stockfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ファイルはどの長さでも (切れていれば `None`)
    fn parse(file: &[u8]) -> Option<Raster> {
        let module = parse_module(file).ok()?;
        let mut fonts = module.resources.iter().filter(|resource| resource.kind == Id::Number(FONT));
        let (Some(font), None) = (fonts.next(), fonts.next()) else { return None };
        let fields = Fields(file.get(font.start..font.start.checked_add(font.len)?)?);
        // dfType の最下位のビットは線の文字。
        if fields.word(0)? != VERSION || fields.word(66)? & 1 != 0 {
            return None;
        }
        let word = |at: usize| fields.word(at).map(i64::from);
        let (height, ascent) = (fields.word(88)?, word(74)?);
        let descent = i64::from(height).checked_sub(ascent)?;
        let longs = [i64::from(height), ascent, descent, word(76)?, word(78)?, word(91)?, word(93)?, word(83)?, 0, word(72)?, word(70)?];
        let (first, last) = (fields.byte(95)?, fields.byte(96)?);
        // 既定の字と区切りの字は、最初の字からの番号で書いてある。
        let (default, space) = (first.checked_add(fields.byte(97)?)?, first.checked_add(fields.byte(98)?)?);
        let tail = [first, last, default, space, fields.byte(80)?, fields.byte(81)?, fields.byte(82)?, fields.byte(90)?, fields.byte(85)?];
        let name = fields.0.get(fields.place(105)?..)?;
        let face = name.get(..name.iter().position(|byte| *byte == 0)?)?.to_vec();
        let letters = (0..=usize::from(last.checked_sub(first)?)).map(|row| fields.letter(row, height)).collect::<Option<Vec<Letter>>>()?;
        Some(Raster { face, longs, tail, letters })
    }

    /// バイト `byte` の表の字。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: 最初から最後までの字はその字、他は既定の字 @test(sake::guests stockfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (無ければ既定の字)
    fn letter(&self, byte: u8) -> Option<&Letter> {
        let [first, _, default, ..] = self.tail;
        let own = |byte: u8| self.letters.get(usize::from(byte.checked_sub(first)?));
        own(byte).or_else(|| own(default))
    }

    /// 1 バイトの字 `byte`。
    ///
    /// # 契約
    /// - 拒む: Windows が測っていない別のフォントから描く字のうち、表に無い制御文字なら `ControlCharacter`
    /// - 後: 表の字。日本語のフォントの、既定の字の 0x80 は [`Cell::Elsewhere`] @test(sake::guests gditext_matches_japanese_windows)。西欧の文字集合の 1252 に文字の無いバイトは幅の無い字 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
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
    /// - 後: TEXTMETRICA の字を UTF-16 にしたもの。最後の字は、日本語の文字集合なら 0xFFFF、他は表の字の中の一番大きいもの @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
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
    /// - 後: 文字集合が SHIFTJIS_CHARSET なら真 @test(sake::guests stockfont_matches_japanese_windows)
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
    /// - 後: 表の字の幅。日本語のフォントの表に無い 0 と 0x0D は 0、2 バイトの字は [`LINKED`] @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
    /// - 後: 字ごとの (字、バイト数) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (分けるだけ)
    pub(super) fn cells(&self, text: &[u8]) -> Result<Vec<(Cell<'_>, usize)>, Gdi32Case> {
        if !self.doubles() {
            return text.iter().map(|byte| Ok((self.single(*byte)?, 1))).collect();
        }
        let cell = |unit: Unit| match unit.trail() {
            Some(trail) => {
                let units = drawn_japanese(&[unit.first(), trail]).unwrap_or_default();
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
    /// - 後: 自分の字は表の幅、つないだフォントの字は [`LINKED`]、0x80 は [`ELSEWHERE`]、他は 0 @test(sake::guests gditext_matches_japanese_windows) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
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
#[save(transparent)]
pub(in crate::win) struct Rasters([Option<Raster>; 3]);

/// 点の文字のフォントのファイルか (拡張子 .fon。大文字と小文字は区別しない)。
///
/// # 契約
/// - 後: 名前が .fon で終われば真 @test(the_stock_raster_files_are_read)
pub(super) fn is_raster(font: &MachineFont<'_>) -> bool {
    font.name.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("fon"))
}

impl Rasters {
    /// 添えた機械のフォント `fonts` から、`code_page` の Windows が標準のフォントに使うものを読む。
    ///
    /// # 契約
    /// - 拒む: 読めない .fon があれば `Unsupported::MachineFont` (ファイルの名前) @test(the_fonts_of_the_code_page_are_loaded)
    /// - 後: [`StockRaster::file`] の名前 (大文字と小文字は区別しない) のファイルのフォント @test(the_fonts_of_the_code_page_are_loaded)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ファイルはどの長さでも (読むだけ)
    pub(in crate::win) fn load(fonts: &[MachineFont<'_>], code_page: CodePage) -> Result<Rasters, End> {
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
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn raster_of(gdi: &Gdi, dc: super::TextDc) -> Option<&Raster> {
    let font = gdi.dc_ref(Hgdi(dc.handle()))?.font.handle();
    let chosen = StockRaster::ALL.iter().zip(&gdi.rasters.0).find(|(stock, _)| gdi.stock(stock.index()) == Some(font));
    chosen.and_then(|(_, raster)| raster.as_ref())
}

#[cfg(test)]
mod tests;
