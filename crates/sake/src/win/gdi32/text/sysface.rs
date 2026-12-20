//! 機械のフォントのファイル (C:\Windows\Fonts の TrueType と TrueType の集まり) の面の読み出し。
//!
//! 一つのファイルは TrueType (目録が頭) か TrueType の集まり (`ttcf`、面ごとの目録の位置の表) で、
//! 面ごとに名前 1 (ファミリ) の全ての言語の綴り・文字の対応 (cmap)・埋め込みビットマップ (EBLC と EBDT) の
//! 大きさごとの組を読む。グリフの寸法と点はビットマップから引く。OpenType の仕様 (Microsoft Learn の
//! EBLC・EBDT・TTC の見出し) に従う。

use super::ttf::{Reader, character_map, tables_at};

/// 埋め込みビットマップの一つの大きさ (EBLC の BitmapSize)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strike {
    /// 縦の 1 em の画素の数 (ppemY)。
    pub ppem: u8,
    /// 横書きの行の上の高さ (hori の ascender)。
    pub ascender: i8,
    /// 横書きの行の下の深さ (hori の descender、下向きが負)。
    pub descender: i8,
    /// 最も広いグリフの幅 (hori の widthMax)。
    pub width_max: u8,
    /// 部分表の配列の EBLC の頭からの位置。
    array: usize,
    /// 部分表の数。
    count: usize,
}

/// グリフの寸法 (EBLC・EBDT の bigGlyphMetrics の横書きの欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphMetrics {
    /// 点の行の数。
    pub height: u8,
    /// 点の列の数。
    pub width: u8,
    /// 原点から点の左端まで。
    pub bearing_x: i8,
    /// 基準線から点の上端まで。
    pub bearing_y: i8,
    /// 送り幅。
    pub advance: u8,
}

/// 埋め込みビットマップのグリフ: 寸法と点 (上の行から、行ごとに左の点から最上位のビットに詰める)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 寸法。
    pub metrics: GlyphMetrics,
    /// 点の行の並び (一行は `width` を 8 で切り上げたバイト)。
    pub rows: Vec<u8>,
}

/// 一つの面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// 名前 1 (ファミリ) の (3, 1) の全ての言語の綴り (名前表の順、重なりは一つ)。
    pub names: Vec<Vec<u16>>,
    /// 英語 (0x409) の名前 1。無ければ空。
    pub english: Vec<u16>,
    /// 文字の対応 (Unicode の符号位置からグリフの番号、符号位置の順)。
    pub cmap: Vec<(u32, u16)>,
    /// 埋め込みビットマップの大きさ (EBLC の順)。
    pub strikes: Vec<Strike>,
    /// em の単位 (head の unitsPerEm)。
    pub upm: u16,
    /// 行の高さ (OS/2 の usWinAscent + usWinDescent)。
    pub win_line: u32,
    /// EBLC のファイルの中の場所。
    eblc: Span,
    /// EBDT のファイルの中の場所。
    ebdt: Span,
}

/// 表のファイルの中の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    /// ファイルの頭からの位置。
    start: usize,
    /// 長さ。
    len: usize,
}

impl Span {
    /// ファイル `file` の中の表の切れ端。
    ///
    /// # 契約
    /// - 拒む: ファイルに収まらなければ `None`
    /// - 後: 位置から長さの切れ端 @test(the_pgothic_twelve_pixel_letters_are_read_from_the_strike)
    ///
    /// 篩型で絞らない: 位置と長さはどの値でも (切るだけ)
    #[flux_rs::spec(fn(Self, &[u8]) -> Option<&[u8]>)]
    fn of(self, file: &[u8]) -> Option<&[u8]> {
        file.get(self.start..self.start.checked_add(self.len)?)
    }
}

impl Face {
    /// 行の高さ (usWinAscent + usWinDescent) が em の単位と同じか (正の lfHeight の大きさが em の画素の数と同じになる)。
    ///
    /// # 契約
    /// - 後: usWinAscent + usWinDescent = unitsPerEm なら真 @test(the_pgothic_dialog_font_has_measured_base_units)
    #[must_use]
    pub fn line_is_em(&self) -> bool {
        self.win_line == u32::from(self.upm)
    }
}

/// 一つのフォントのファイル: 中身と面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFile {
    /// ファイルの中身。
    bytes: Vec<u8>,
    /// 面 (TTC の目録の順)。
    pub faces: Vec<Face>,
}

/// TTC の見出しの印。
const TTC_TAG: u32 = u32::from_be_bytes(*b"ttcf");

/// 面の目録の位置: TTC なら見出しの表の位置、TrueType なら 0 だけ。
///
/// # 契約
/// - 拒む: TTC の見出しを読めなければ `None`
/// - 後: TTC は numFonts の目録の位置、他は `[0]` @test(the_collection_faces_are_named_in_every_language)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<usize>>)]
fn directories(bytes: &[u8]) -> Option<Vec<usize>> {
    let r = Reader { bytes };
    if r.u32(0)? != TTC_TAG {
        return Some(vec![0]);
    }
    let count = usize::try_from(r.u32(8)?).ok()?;
    let mut dirs = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(4)?.checked_add(12)?;
        dirs.push(usize::try_from(r.u32(at)?).ok()?);
    }
    Some(dirs)
}

/// 名前表の名前 1 の (3, 1) の綴り: 全ての言語と英語 (0x409)。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: (全ての言語の綴りを名前表の順に重なりを除いて, 最後の英語の綴り) @test(the_collection_faces_are_named_in_every_language)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader) -> Option<(Vec<Vec<u16>>, Vec<u16>)>)]
pub(super) fn family_names(name: Reader<'_>) -> Option<(Vec<Vec<u16>>, Vec<u16>)> {
    let count = usize::from(name.u16(2)?);
    let storage = usize::from(name.u16(4)?);
    let mut names: Vec<Vec<u16>> = Vec::new();
    let mut english = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(12)?.checked_add(6)?;
        let key = (name.u16(at)?, name.u16(at.checked_add(2)?)?, name.u16(at.checked_add(6)?)?);
        if key != (3, 1, 1) {
            continue;
        }
        let language = name.u16(at.checked_add(4)?)?;
        let length = usize::from(name.u16(at.checked_add(8)?)?);
        let base = storage.checked_add(usize::from(name.u16(at.checked_add(10)?)?))?;
        let mut units = Vec::new();
        for k in 0..length.checked_div(2)? {
            units.push(name.u16(base.checked_add(k.checked_mul(2)?)?)?);
        }
        if language == 0x409 {
            english.clone_from(&units);
        }
        if !names.contains(&units) {
            names.push(units);
        }
    }
    Some((names, english))
}

/// EBLC の大きさの並び。
///
/// # 契約
/// - 拒む: 版 2 の見出しか BitmapSize を読めなければ `None`
/// - 後: BitmapSize ごとの ppemY・hori の ascender・descender・widthMax・部分表の配列の位置と数 (EBLC の順) @test(the_gothic_strikes_cover_seven_to_twenty_two_pixels)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Reader) -> Option<Vec<Strike>>)]
fn strikes(eblc: Reader<'_>) -> Option<Vec<Strike>> {
    if eblc.u32(0)? != 0x0002_0000 {
        return None;
    }
    let count = usize::try_from(eblc.u32(4)?).ok()?;
    let mut out = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(48)?.checked_add(8)?;
        let byte = |offset: usize| eblc.bytes.get(at.checked_add(offset)?).copied();
        out.push(Strike {
            ppem: byte(45)?,
            ascender: byte(16)?.cast_signed(),
            descender: byte(17)?.cast_signed(),
            width_max: byte(18)?,
            array: usize::try_from(eblc.u32(at)?).ok()?,
            count: usize::try_from(eblc.u32(at.checked_add(8)?)?).ok()?,
        });
    }
    Some(out)
}

impl FontFile {
    /// ファイルの中身から面を読む。
    ///
    /// # 契約
    /// - 拒む: 目録・名前表・cmap・head・OS/2・EBLC・EBDT を読めない面があれば `None`
    /// - 後: 目録の順の面 (名前・文字の対応・埋め込みビットマップの大きさ) @test(the_collection_faces_are_named_in_every_language)
    ///
    /// 篩型で絞らない: 中身はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(Vec<u8>) -> Option<FontFile>)]
    pub fn parse(bytes: Vec<u8>) -> Option<FontFile> {
        let mut faces = Vec::new();
        for dir in directories(&bytes)? {
            let tables = tables_at(&bytes, dir)?;
            let (names, english) = family_names(tables.get(*b"name")?)?;
            let cmap = character_map(tables.get(*b"cmap")?)?;
            let strikes = strikes(tables.get(*b"EBLC")?)?;
            let upm = tables.get(*b"head")?.u16(18)?;
            let os2 = tables.get(*b"OS/2")?;
            let win_line = u32::from(os2.u16(74)?).checked_add(u32::from(os2.u16(76)?))?;
            let (start, len) = tables.span(*b"EBLC")?;
            let eblc = Span { start, len };
            let (start, len) = tables.span(*b"EBDT")?;
            let ebdt = Span { start, len };
            faces.push(Face { names, english, cmap, strikes, upm, win_line, eblc, ebdt });
        }
        Some(FontFile { bytes, faces })
    }

    /// 面 `face` の大きさ `strike` のグリフ `glyph` の埋め込みビットマップ。
    ///
    /// # 契約
    /// - 拒む: 面か大きさが無い、そのグリフのビットマップが無い、扱わない形 (index 1 から 5 と image 1・2・5・6・7 の他)、読めなければ `None`
    /// - 後: グリフの寸法と、点を行ごとにバイトの境で揃えた並び @test(the_pgothic_twelve_pixel_letters_are_read_from_the_strike)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, usize, usize, u16) -> Option<Bitmap>)]
    pub fn bitmap(&self, face: usize, strike: usize, glyph: u16) -> Option<Bitmap> {
        let face = self.faces.get(face)?;
        let strike = face.strikes.get(strike)?;
        let eblc = Reader { bytes: face.eblc.of(&self.bytes)? };
        let ebdt = face.ebdt.of(&self.bytes)?;
        let (format, at, size, constant) = locate(&eblc, strike, glyph)?;
        image(ebdt, format, at, size, constant)
    }
}

/// グリフの点の場所: (image の形, EBDT の中の位置, 長さ, EBLC にある寸法)。
type Located = (u16, usize, usize, Option<GlyphMetrics>);

/// bigGlyphMetrics (8 バイト) の横書きの欄。
///
/// # 契約
/// - 拒む: 8 バイトを読めなければ `None`
/// - 後: 高さ・幅・横の bearing・送り幅 @test(the_pgothic_twelve_pixel_letters_are_read_from_the_strike)
///
/// 篩型で絞らない: 位置はどの値でも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Option<GlyphMetrics>)]
fn big_metrics(bytes: &[u8], at: usize) -> Option<GlyphMetrics> {
    let field = |offset: usize| bytes.get(at.checked_add(offset)?).copied();
    Some(GlyphMetrics { height: field(0)?, width: field(1)?, bearing_x: field(2)?.cast_signed(), bearing_y: field(3)?.cast_signed(), advance: field(4)? })
}

/// 大きさ `strike` の部分表の配列からグリフ `glyph` の点の場所を引く。
///
/// # 契約
/// - 拒む: そのグリフを持つ部分表が無い、index の形が 1 から 5 の他、読めなければ `None`
/// - 後: その部分表の image の形・EBDT の中の点の位置と長さ・(index 2 と 5 は) EBLC の寸法 @test(the_pgothic_twelve_pixel_letters_are_read_from_the_strike)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Reader, &Strike, u16) -> Option<Located>)]
fn locate(eblc: &Reader<'_>, strike: &Strike, glyph: u16) -> Option<Located> {
    for index in 0..strike.count {
        let entry = strike.array.checked_add(index.checked_mul(8)?)?;
        let (first, last) = (eblc.u16(entry)?, eblc.u16(entry.checked_add(2)?)?);
        if glyph < first || glyph > last {
            continue;
        }
        let sub = strike.array.checked_add(usize::try_from(eblc.u32(entry.checked_add(4)?)?).ok()?)?;
        let (index_format, image_format) = (eblc.u16(sub)?, eblc.u16(sub.checked_add(2)?)?);
        let data = usize::try_from(eblc.u32(sub.checked_add(4)?)?).ok()?;
        let nth = usize::from(glyph.checked_sub(first)?);
        let body = sub.checked_add(8)?;
        return match index_format {
            1 => {
                let at = body.checked_add(nth.checked_mul(4)?)?;
                let (start, end) = (usize::try_from(eblc.u32(at)?).ok()?, usize::try_from(eblc.u32(at.checked_add(4)?)?).ok()?);
                Some((image_format, data.checked_add(start)?, end.checked_sub(start)?, None))
            }
            3 => {
                let at = body.checked_add(nth.checked_mul(2)?)?;
                let (start, end) = (usize::from(eblc.u16(at)?), usize::from(eblc.u16(at.checked_add(2)?)?));
                Some((image_format, data.checked_add(start)?, end.checked_sub(start)?, None))
            }
            2 => {
                let size = usize::try_from(eblc.u32(body)?).ok()?;
                Some((image_format, data.checked_add(nth.checked_mul(size)?)?, size, Some(big_metrics(eblc.bytes, body.checked_add(4)?)?)))
            }
            4 => {
                let count = usize::try_from(eblc.u32(body)?).ok()?;
                (0..count).find_map(|k| {
                    let at = body.checked_add(4)?.checked_add(k.checked_mul(4)?)?;
                    (eblc.u16(at)? == glyph).then_some(())?;
                    let (start, end) = (usize::from(eblc.u16(at.checked_add(2)?)?), usize::from(eblc.u16(at.checked_add(6)?)?));
                    Some((image_format, data.checked_add(start)?, end.checked_sub(start)?, None))
                })
            }
            5 => {
                let size = usize::try_from(eblc.u32(body)?).ok()?;
                let metrics = big_metrics(eblc.bytes, body.checked_add(4)?)?;
                let count = usize::try_from(eblc.u32(body.checked_add(12)?)?).ok()?;
                (0..count).find_map(|k| {
                    (eblc.u16(body.checked_add(16)?.checked_add(k.checked_mul(2)?)?)? == glyph).then_some(())?;
                    Some((image_format, data.checked_add(k.checked_mul(size)?)?, size, Some(metrics)))
                })
            }
            _ => None,
        };
    }
    None
}

/// EBDT の点を寸法と行の並びにする。
///
/// # 契約
/// - 拒む: image の形が 1・2・5・6・7 の他、形 5 で EBLC の寸法が無い、点が足りなければ `None`
/// - 後: 寸法 (形 1・2 は smallGlyphMetrics、6・7 は bigGlyphMetrics、5 は EBLC) と、ビットで詰めた点 (形 2・5・7) をバイトの境で揃えた行 @test(the_pgothic_twelve_pixel_letters_are_read_from_the_strike)
///
/// 篩型で絞らない: 位置と長さはどの値でも (読むだけ)
#[flux_rs::spec(fn(&[u8], u16, usize, usize, Option<GlyphMetrics>) -> Option<Bitmap>)]
fn image(ebdt: &[u8], format: u16, at: usize, size: usize, constant: Option<GlyphMetrics>) -> Option<Bitmap> {
    let glyph = ebdt.get(at..at.checked_add(size)?)?;
    let (metrics, skip, packed) = match format {
        1 | 2 => {
            let small = |offset: usize| glyph.get(offset).copied();
            (GlyphMetrics { height: small(0)?, width: small(1)?, bearing_x: small(2)?.cast_signed(), bearing_y: small(3)?.cast_signed(), advance: small(4)? }, 5, format == 2)
        }
        5 => (constant?, 0, true),
        6 | 7 => (big_metrics(glyph, 0)?, 8, format == 7),
        _ => return None,
    };
    let bits = glyph.get(skip..)?;
    let (width, height) = (usize::from(metrics.width), usize::from(metrics.height));
    let stride = width.div_ceil(8);
    let mut rows = vec![0u8; stride.checked_mul(height)?];
    for y in 0..height {
        for x in 0..width {
            let bit = if packed { y.checked_mul(width)?.checked_add(x)? } else { y.checked_mul(stride)?.checked_mul(8)?.checked_add(x)? };
            if bits.get(bit / 8)? & (0x80 >> (bit % 8)) != 0 {
                *rows.get_mut(y.checked_mul(stride)?.checked_add(x / 8)?)? |= 0x80 >> (x % 8);
            }
        }
    }
    Some(Bitmap { metrics, rows })
}

#[cfg(test)]
mod tests;
