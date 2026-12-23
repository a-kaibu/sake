//! 点の文字のフォント (C:\Windows\Fonts の .fon)。標準のフォントの OEM_FIXED_FONT・SYSTEM_FONT・SYSTEM_FIXED_FONT の字を読む。
//!
//! .fon は 16 ビットの Windows の実行ファイル (NE) で、RT_FONT の資源が一つの大きさのフォント (FNT)。形は Microsoft の「Font-File Format」
//! (Windows 3.x の版 0x200) に従う: 118 バイトの見出し、文字ごとの幅と像の位置の表、像。像は 8 画素の幅の列ごとに、上の行から並ぶ。

use sake_win16::ne::{Id, parse as parse_module};

use super::encoding::{Unit, units};
use super::system::SHIFTJIS_CHARSET;
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::gdi32::{Gdi, Hgdi};

/// 資源の種類 RT_FONT。
const FONT: u16 = 8;
/// 読む FNT の版 (Windows 2.x と 3.x の点の文字)。
const VERSION: u16 = 0x200;
/// 文字の表の始まり。
const TABLE: usize = 118;
/// 文字の表の一行のバイト数 (幅と像の位置)。
const ROW: usize = 4;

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
    #[flux_rs::spec(fn(Self) -> u32)]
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
    #[flux_rs::spec(fn(Self, CodePage) -> &str)]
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Letter {
    /// 送り幅。
    width: u16,
    /// 灯す点の (左からの列, 上からの行)。
    pub(super) lit: Vec<(i64, i64)>,
}

/// 点の文字のフォント一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Raster {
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
    /// 2 バイトの字。フォントは持たず、Windows は機械につないだ別のフォントの字を、半分の字二つの幅で描く。
    Double,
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
    #[flux_rs::spec(fn(&Self, usize) -> Option<u8>)]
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
    #[flux_rs::spec(fn(&Self, usize) -> Option<u16>)]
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
    #[flux_rs::spec(fn(&Self, usize) -> Option<usize>)]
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
    #[flux_rs::spec(fn(&Self, usize, u16) -> Option<Letter>)]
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
    #[flux_rs::spec(fn(&[u8]) -> Option<Raster>)]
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

    /// バイト `byte` の字。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: 最初から最後までの字はその字、他は既定の字 @test(sake::guests stockfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (無ければ既定の字)
    #[flux_rs::spec(fn(&Self, u8) -> Option<&Letter>)]
    fn letter(&self, byte: u8) -> Option<&Letter> {
        let [first, _, default, ..] = self.tail;
        let own = |byte: u8| self.letters.get(usize::from(byte.checked_sub(first)?));
        own(byte).or_else(|| own(default))
    }

    /// 932 の 2 バイトの字を持つ文字集合か。
    ///
    /// # 契約
    /// - 後: 文字集合が SHIFTJIS_CHARSET なら真 @test(sake::guests stockfont_matches_japanese_windows)
    pub(super) const fn doubles(&self) -> bool {
        let [.., charset] = self.tail;
        charset == SHIFTJIS_CHARSET
    }

    /// 文字集合の番号 `code` (0xFF を超えれば 2 バイトの字) の送り幅。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: [`step`](Self::step) の幅 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<i64>)]
    pub(super) fn code_step(&self, code: u32) -> Option<i64> {
        match u8::try_from(code) {
            Ok(byte) => Some(self.step(Cell::Own(self.letter(byte)?))),
            Err(_) => Some(self.step(Cell::Double)),
        }
    }

    /// 文字列 `text` の字。日本語の文字集合のフォントなら 932 の先のバイトと続くバイトの対を一つの字にする。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: 字ごとの (字、バイト数) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (分けるだけ)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<Vec<(Cell, usize)>>)]
    pub(super) fn cells(&self, text: &[u8]) -> Option<Vec<(Cell<'_>, usize)>> {
        if !self.doubles() {
            return text.iter().map(|byte| Some((Cell::Own(self.letter(*byte)?), 1))).collect();
        }
        let cell = |unit: Unit| Some((if unit.is_double() { Cell::Double } else { Cell::Own(self.letter(unit.first())?) }, unit.byte_len()));
        let mut units = units(text);
        core::iter::from_fn(|| units.read()).map(cell).collect()
    }

    /// 字 `cell` の送り幅。
    ///
    /// # 契約
    /// - 後: 自分の字は表の幅、2 バイトの字は一番広い幅 (日本語のフォントの半分の字二つ) @test(sake::guests stockfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self, Cell) -> i64)]
    pub(super) fn step(&self, cell: Cell<'_>) -> i64 {
        let [_, _, _, _, _, _, widest, ..] = self.longs;
        match cell {
            Cell::Own(letter) => i64::from(letter.width),
            Cell::Double => widest,
        }
    }
}

/// 標準のフォントごとの、点の文字のフォント (添えたファイルに無ければ `None`)。
#[derive(Debug, Default)]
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
    #[flux_rs::spec(fn(&[MachineFont], CodePage) -> Result<Rasters, End>)]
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
/// - 後: 点の文字の標準のフォントを選んでいて、そのファイルを添えてあればフォント、他は (DC でないハンドルも) `None` @test(sake::guests stockfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, u32) -> Option<&Raster>)]
pub(super) fn raster_of(gdi: &Gdi, dc: u32) -> Option<&Raster> {
    let font = gdi.dc_ref(Hgdi(dc))?.font;
    let chosen = StockRaster::ALL.iter().zip(&gdi.rasters.0).find(|(stock, _)| gdi.stock(stock.index()) == Some(font));
    chosen.and_then(|(_, raster)| raster.as_ref())
}

#[cfg(test)]
mod tests;
