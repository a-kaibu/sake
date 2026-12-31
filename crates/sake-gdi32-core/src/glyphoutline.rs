//! GetGlyphOutlineW: 機械のフォントの字の形 (GGO_BITMAP と GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP・GGO_GRAY8_BITMAP)。
//!
//! Windows (guest/glyphhash.golden・glyphforms.golden の CP932 の全ての字、guest/fonttrial.golden・guest/fontbold.golden の字の画素) で
//! 測った規則:
//! - 命令を実行した輪郭 ([`super::bytecode`]) を縦横 k 倍 (GRAY2・4・8 は 2・4・8、GGO_BITMAP は 1) の標本の升目に置いて走査し
//!   ([`super::cleartype::Scan`])、画素の濃さは灯った標本の数 (0 から k²)。細い所の標本はフォントの選ぶ SCANTYPE で補う。
//! - 黒い箱は輪郭の点 (制御点も) の範囲の標本を含む画素。GLYPHMETRICS の高さと原点は行の箱 (上がりと下がり) の外を切った値で、
//!   必要な大きさと書かれる行は切らない。
//! - 太さ 700 は濃さを右へ 1 画素ずらして足し、k² で止める。黒い箱も 1 画素広がる。
//! - 行は DWORD に揃え、GGO_BITMAP は左の画素が上の位の 1 ビット、他は 1 画素 1 バイト。
//! - 輪郭の無い字は必要な大きさ 0、黒い箱は原点 (0, 0) の 1 × 1。
//! - NULL の DC と、既定のビットマップのフォントと、足りないバッファは何も書かずに GDI_ERROR。大きさ 0 かバッファ NULL なら
//!   GLYPHMETRICS だけを書く。大きいバッファは渡した大きさの全体を書く (形の後ろは 0)。最後のエラーは変えない。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent, host_len};
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::glyphform::{Shade, packed};
use crate::indexed::Format;
use crate::lettering::{Lettered, refused, system_halt, translated};
use crate::typeface::{system, truetype, wire};
use crate::fonted;

mod shape;
#[cfg(test)]
mod tests;

pub use self::shape::{ANTIALIASED_QUALITY, grayed, smoothing};
use self::shape::drawn;

/// 字の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    /// 文字 (Unicode の符号位置)。
    Letter(u32),
    /// グリフの番号 (GGO_GLYPH_INDEX)。
    Index(u16),
}

/// GetGlyphOutline の引数。
type Arguments = (Hdc, Number, Number, Va, DataLength, Va, Va);

/// GetGlyphOutline の失敗の答え。
const GDI_ERROR: u32 = u32::MAX;
/// MAT2 の単位行列 (FIXED は小数の 16 ビットが先)。
const IDENTITY: [u32; 4] = [0x0001_0000, 0, 0, 0x0001_0000];

/// 引数で渡された MAT2 が単位行列か。
///
/// # 契約
/// - 拒む: 読めなければ `OtherGlyphMatrix`
/// - 後: 4 つの FIXED が単位行列なら真 @test(a_null_dc_answers_only_an_identity_matrix)
fn is_identity(guest: &mut Guest<'_>, matrix: Va) -> Result<bool, Halt> {
    let bytes = guest.read_vec(matrix, 16).or_fault()?.map_err(|_fault| refused(Gdi32Case::OtherGlyphMatrix))?;
    Ok(bytes == IDENTITY.map(u32::to_le_bytes).concat())
}

/// 出力先へ書く。書けなければ `case` で断る。
fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8], case: Gdi32Case) -> Result<(), Halt> {
    guest.write(at, bytes).or_fault()?.map_err(|_fault| refused(case))
}

/// `GetGlyphOutlineW(DC, 文字, 形式, GLYPHMETRICS, 大きさ, バッファ, MAT2)`。
///
/// # 契約
/// - 拒む: [`answered`] の拒むもの、番号が 16 ビットに収まらないグリフ
/// - 後: [`answered`] の答え @test(a_null_dc_answers_only_an_identity_matrix) @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests glyphsizes::the_default_host_matches_windows) @test(sake::guests glyphwidths::the_default_host_matches_windows) @test(sake::guests glyphlarge::the_default_host_matches_windows) @test(sake::guests glyphwhole::the_default_host_matches_windows) @test(sake::guests glyphdense::the_default_host_matches_windows)
pub fn get_glyph_outline_w(mut lent: Lettered<'_>, (dc, code, format, metrics, size, buffer, matrix): Arguments) -> Result<Answer, Halt> {
    let Format { form, indexed } = Format::of(format.0);
    let code = if indexed { Code::Index(u16::try_from(code.0).map_err(|_| refused(Gdi32Case::OtherGlyphFormat))?) } else { Code::Letter(code.0) };
    answered(&mut lent, code, Asked { dc: dc.0, format: form, metrics, size: size.0, buffer, matrix })
}

/// `GetGlyphOutlineA(DC, 文字, 形式, GLYPHMETRICS, 大きさ, バッファ, MAT2)`。メモリのフォントは GGO_BITMAP の字を描く。
///
/// # 契約
/// - 拒む: メモリのフォントの GGO_BITMAP でない形式と ASCII 外の文字と走査変換できないグリフと書けない出力先、他は [`answered`] の拒むもの
/// - 後: 機械のフォントは [`answered`] の答え (文字集合で綴れない文字は 0 と ERROR_INVALID_PARAMETER)。メモリのフォントは必要なバイト数を返し、
///   バッファが足りればビットマップを、gm が NULL でなければ GLYPHMETRICS を書く @test(a_null_dc_answers_only_an_identity_matrix) @test(sake::guests gdifont::the_default_host_matches_windows)
pub fn get_glyph_outline_a(mut lent: Lettered<'_>, (dc, ch, format, gm, size, buf, matrix): Arguments) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    translated(lent.fonts, dc.0)?;
    let Some((font, logical)) = fonted::memfont(lent.fonts, dc.0) else {
        let charset = match fonted::system_face(lent.fonts, dc.0) {
            Some((face, logical)) => system::charset(logical.charset(), face.code_page).ok_or_else(|| refused(Gdi32Case::UnmeasuredSystemFont))?,
            None => system::dialog_charset(lent.code_page),
        };
        let Some(code) = system::Spelled::of(ch.0, charset).code(charset) else {
            return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
        };
        return answered(&mut lent, Code::Letter(code), Asked { dc: dc.0, format: format.0, metrics: gm, size: size.0, buffer: buf, matrix });
    };
    if format.0 != 1 {
        return Err(refused(Gdi32Case::OtherGlyphFormat));
    }
    if ch.0 > 0xFF {
        return Err(refused(Gdi32Case::NonAsciiCharacter));
    }
    let outline = truetype::glyph_outline(font, logical, ch.0).ok_or_else(|| refused(Gdi32Case::GlyphNotScanConvertible))?;
    let truetype::Outline { need, bx, by, ox, oy, inc, bits } = outline;
    let need = u32::try_from(need).map_err(|_| refused(Gdi32Case::TooWide))?;
    let gmb = wire::glyphmetrics_bytes(wire::GlyphMetrics { black: Size { width: bx, height: by }, origin: Point { x: ox, y: oy }, advance: inc }).ok_or_else(|| refused(Gdi32Case::TooWide))?;
    if gm.get() != 0 {
        put(&mut lent.guest, gm, &gmb, Gdi32Case::UnwritableGlyphMetrics)?;
    }
    if buf.get() != 0 && size.0 >= need && !bits.is_empty() {
        put(&mut lent.guest, buf, &bits, Gdi32Case::UnwritableBitmap)?;
    }
    Ok(Answer::fail(WinError::SUCCESS, need))
}

/// GetGlyphOutline の、文字の他の引数。
#[derive(Clone, Copy, Debug)]
struct Asked {
    /// DC。
    dc: u32,
    /// GGO の形式。
    format: u32,
    /// GLYPHMETRICS の番地。
    metrics: Va,
    /// バッファの大きさ。
    size: u32,
    /// バッファの番地。
    buffer: Va,
    /// MAT2 の番地。
    matrix: Va,
}

/// 字 `code` の形を答える。
///
/// # 契約
/// - 拒む: DC でないハンドル、メモリのフォント、[`Shade::of`] に無い形式、単位行列でない MAT2、[`drawn`] の拒むもの、輪郭の無い字への空でないバッファ、書けない出力先
/// - 後: NULL の DC と既定のフォントと足りないバッファは何も書かずに GDI_ERROR。他は GLYPHMETRICS を書き、バッファがあれば渡した大きさまで形 (後ろは 0) を書き、
///   形の大きさを返す。最後のエラーは変えない @test(a_null_dc_answers_only_an_identity_matrix) @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows)
fn answered(lent: &mut Lettered<'_>, code: Code, Asked { dc, format, metrics, size, buffer, matrix }: Asked) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc));
    let shade = Shade::of(format).ok_or_else(|| refused(Gdi32Case::OtherGlyphFormat))?;
    if !is_identity(&mut lent.guest, matrix)? {
        return Err(refused(Gdi32Case::OtherGlyphMatrix));
    }
    if dc == 0 {
        return Ok(Answer::new(GDI_ERROR));
    }
    if lent.fonts.state(Hgdi(dc)).is_none() {
        return Err(refused(Gdi32Case::NotDc));
    }
    translated(lent.fonts, dc)?;
    if fonted::memfont(lent.fonts, dc).is_some() {
        return Err(refused(Gdi32Case::UnmeasuredSystemFont));
    }
    let Some((face, logical)) = fonted::system_face(lent.fonts, dc) else {
        fonted::default_font(lent.fonts, dc)?;
        return Ok(Answer::new(GDI_ERROR));
    };
    let (form, advance) = drawn(lent.fonts.files(), face, logical, code, shade).map_err(system_halt)?;
    let (stride, need) = form.as_ref().map(|form| shade.need(form.rows.iter().map(Vec::len))).absent(Absent::Empty, (0, 0));
    let room = host_len(size);
    let filled = buffer.get() != 0 && room != 0;
    if filled && room < need {
        return Ok(Answer::new(GDI_ERROR));
    }
    if filled && form.is_none() {
        return Err(refused(Gdi32Case::BlankGlyphBuffer));
    }
    let (width, height, left, top) = form.as_ref().map(|form| (form.width, form.height, form.left, form.top)).absent(Absent::Empty, (1, 1, 0, 0));
    let bytes = wire::glyphmetrics_bytes(wire::GlyphMetrics { black: Size { width, height }, origin: Point { x: left, y: top }, advance: i64::from(advance) }).ok_or_else(|| refused(Gdi32Case::TooWide))?;
    put(&mut lent.guest, metrics, &bytes, Gdi32Case::UnwritableGlyphMetrics)?;
    if filled {
        let mut bytes: Vec<u8> = form.iter().flat_map(|form| &form.rows).flat_map(|line| packed(line, shade, stride)).collect();
        bytes.resize(room, 0);
        put(&mut lent.guest, buffer, &bytes, Gdi32Case::UnwritableBitmap)?;
    }
    Ok(Answer::new(u32::try_from(need).map_err(|_| refused(Gdi32Case::TooWide))?))
}
