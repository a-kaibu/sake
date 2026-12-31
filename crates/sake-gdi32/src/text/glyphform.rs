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

use sake_gdi32_core::typeface::system::Stepping;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use crate::text::TextDc;
use sake::win::args::{DataLength, Hdc, Number};
use super::{default_font, memfont_of, sysfont_of, system, system_error, wire};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake_gdi32_core::indexed::Format;
use crate::Gdi;
use crate::api::dc_ref_of;
use system::SystemError;


use sake_gdi32_core::scaling::Rows;
pub(super) use sake_gdi32_core::glyphform::{Form, LineBox, Shade, Smoothing, form};
use sake_gdi32_core::glyphform::{is_gray_measured, is_measured, packed};

/// ANTIALIASED_QUALITY。
pub(super) const ANTIALIASED_QUALITY: u8 = 4;

/// 字の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Code {
    /// 文字 (Unicode の符号位置)。
    Letter(u32),
    /// グリフの番号 (GGO_GLYPH_INDEX)。
    Index(u16),
}

/// 字の形の関数。
pub static APIS: [Api; 1] = [api!(Gdi32, "GetGlyphOutlineW", get_glyph_outline_w)];

/// GetGlyphOutline の失敗の答え。
const GDI_ERROR: u32 = u32::MAX;
/// MAT2 の単位行列 (FIXED は小数の 16 ビットが先)。
const IDENTITY: [u32; 4] = [0x0001_0000, 0, 0, 0x0001_0000];

/// 引数で渡された MAT2 が単位行列か。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 4 つの FIXED が単位行列なら真 @test(sake::guests fonttrial::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — メモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<bool, End>)]
fn is_identity(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, matrix: u32) -> Result<bool, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(matrix), 16).or_unsupported(api, Gdi32Case::OtherGlyphMatrix)?;
    Ok(bytes == IDENTITY.map(u32::to_le_bytes).concat())
}

/// 面がその大きさに持つ滑らかさの手段。
///
/// # 契約
/// - 後: gasp が灰色にすれば [`Smoothing::Gray`]、他は埋め込みのビットマップがあれば [`Smoothing::Strike`] @test(sake::guests glyphindex::the_default_host_matches_windows)
pub(super) fn smoothing(found: &system::Sized<'_>) -> Smoothing {
    match found.size.square() {
        Some(ppem) if found.face.grays(ppem) == Some(true) => Smoothing::Gray,
        Some(ppem) if found.face.has_strike(ppem) => Smoothing::Strike,
        _ => Smoothing::Plain,
    }
}

/// グリフ `glyph` を灰色の滑らかさの命令で描いた形 (輪郭の無い字は `None`) と、命令の送り幅。
///
/// # 契約
/// - 拒む: 確かめていない大きさか太字 ([`is_gray_measured`]) は `Unmeasured`、命令を実行できないか走査変換できなければ `Undrawable`
/// - 後: 行の箱 `lines` で切った形と送り幅 @test(sake::guests glyphindex::the_default_host_matches_windows)
pub(super) fn grayed(found: &system::Sized<'_>, glyph: u16, shade: Shade, lines: LineBox) -> Result<(Option<Form>, i32), SystemError> {
    if !is_gray_measured(found.size, found.bold, smoothing(found)) {
        return Err(SystemError::Unmeasured);
    }
    let hinted = found.file.gray_hinted(found.face, glyph, found.size).ok_or(SystemError::Undrawable)?;
    if hinted.contours.iter().all(Vec::is_empty) {
        return Ok((None, hinted.advance));
    }
    Ok((Some(form(&hinted, shade, false, lines).ok_or(SystemError::Undrawable)?), hinted.advance))
}

/// 機械のフォントの字の形と進み。
///
/// ANTIALIASED_QUALITY の濃さの形は灰色の滑らかさの命令 ([`grayed`])、他は白黒の描画の命令で描く。
///
/// # 契約
/// - 拒む: [`system::metrics`] の拒むもの、下線か打ち消し線、測っていない大きさは `Unmeasured`、灰色で描かないグリフの番号は `Unmeasured`、[`system::draws_own_glyph`] でない文字は `Linked`、面に無い文字は `MissingGlyph`、
///   読めないか走査変換できない輪郭は `Undrawable`
/// - 後: 形 (輪郭の無い字は `None`) と進み @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests glyphbits::the_default_host_matches_windows) @test(sake::guests glyphindex::the_default_host_matches_windows)
fn drawn(gdi: &Gdi, face: system::SystemFace, logical: &super::font::Font, code: Code, shade: Shade) -> Result<(Option<Form>, i32), SystemError> {
    let metrics = system::metrics(&gdi.system, face, logical)?;
    let found = system::sized(&gdi.system, face, logical)?;
    let lines = LineBox::from(Rows { ascent: metrics.ascent, descent: metrics.descent });
    let gray = logical.quality() == ANTIALIASED_QUALITY && shade != Shade::Bit;
    if !gray && !is_measured(shade, found.size) {
        return Err(SystemError::Unmeasured);
    }
    let (glyph, spaced) = match code {
        Code::Letter(code) => {
            let placed = match found.placed(code) {
                Err(SystemError::MissingGlyph) if system::is_undefined(code) => found.undefined()?,
                placed => placed?,
            };
            if !system::draws_own_glyph(found.face, code, face.code_page) {
                return Err(SystemError::Linked);
            }
            placed
        }
        Code::Index(glyph) if gray => (glyph, found.stepped(glyph, None)?),
        Code::Index(_) => return Err(SystemError::Unmeasured),
    };
    if gray {
        let (form, outline) = grayed(&found, glyph, shade, lines)?;
        return Ok((form, found.outlined(glyph, Stepping { outline, spaced })?));
    }
    let hinted = found.file.hinted(found.face, glyph, found.size).ok_or(SystemError::Undrawable)?;
    let advance = found.outlined(glyph, Stepping { outline: hinted.advance, spaced })?;
    if hinted.contours.iter().all(Vec::is_empty) {
        return Ok((None, advance));
    }
    Ok((Some(form(&hinted, shade, found.bold, lines).ok_or(SystemError::Undrawable)?), advance))
}

/// `GetGlyphOutlineW(DC, 文字, 形式, GLYPHMETRICS, 大きさ, バッファ, MAT2)`。
///
/// # 契約
/// - 拒む: [`answered`] の拒むもの、メモリのフォントなら `End`
/// - 後: [`answered`] の答え @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests glyphsizes::the_default_host_matches_windows) @test(sake::guests glyphwidths::the_default_host_matches_windows) @test(sake::guests glyphlarge::the_default_host_matches_windows) @test(sake::guests glyphwhole::the_default_host_matches_windows) @test(sake::guests glyphdense::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_glyph_outline_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, code, format, metrics, size, buffer, matrix): (Hdc, Number, Number, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    let Format { form, indexed } = Format::of(format.0);
    let code = if indexed { Code::Index(u16::try_from(code.0).map_err(|_| unsupported("GetGlyphOutlineW", Gdi32Case::OtherGlyphFormat))?) } else { Code::Letter(code.0) };
    answered(ctx, "GetGlyphOutlineW", code, Asked { dc: dc.0, format: form, metrics: metrics.get(), size: size.0, buffer: buffer.get(), matrix: matrix.get() })
}

/// GetGlyphOutline の、文字の他の引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Asked {
    /// DC。
    pub(super) dc: u32,
    /// GGO の形式。
    pub(super) format: u32,
    /// GLYPHMETRICS の番地。
    pub(super) metrics: u32,
    /// バッファの大きさ。
    pub(super) size: u32,
    /// バッファの番地。
    pub(super) buffer: u32,
    /// MAT2 の番地。
    pub(super) matrix: u32,
}

/// 字 `code` の形を答える。
///
/// # 契約
/// - 拒む: DC でないハンドル、メモリのフォント、[`Shade::of`] に無い形式、単位行列でない MAT2、[`drawn`] の拒むもの、輪郭の無い字への空でないバッファ、書けない出力先なら `End`
/// - 後: NULL の DC と既定のフォントと足りないバッファは何も書かずに GDI_ERROR。他は GLYPHMETRICS を書き、バッファがあれば渡した大きさまで形 (後ろは 0) を書き、
///   形の大きさを返す。最後のエラーは変えない @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Code, Asked) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, code: Code, Asked { dc, format, metrics, size, buffer, matrix }: Asked) -> Result<Reply, End> {
    ctx.dll_mut().font_used(dc);
    let shade = Shade::of(format).ok_or(unsupported(api, Gdi32Case::OtherGlyphFormat))?;
    if !is_identity(ctx, api, matrix)? {
        return Err(unsupported(api, Gdi32Case::OtherGlyphMatrix));
    }
    if dc == 0 {
        return Ok(Reply::Return(GDI_ERROR));
    }
    dc_ref_of(ctx.dll(), api, dc)?;
    if memfont_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?).is_some() {
        return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
    }
    let Some((face, logical)) = sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?) else {
        default_font(ctx.dll(), api, TextDc::new(ctx.dll(), api, dc)?)?;
        return Ok(Reply::Return(GDI_ERROR));
    };
    let (form, advance) = drawn(ctx.dll(), face, logical, code, shade).map_err(|error| system_error(api, error))?;
    let (stride, need) = form.as_ref().map(|form| shade.need(form.rows.iter().map(Vec::len))).absent(Absent::Empty, (0, 0));
    let room = host_len(size);
    let filled = buffer != 0 && room != 0;
    if filled && room < need {
        return Ok(Reply::Return(GDI_ERROR));
    }
    if filled && form.is_none() {
        return Err(unsupported(api, Gdi32Case::BlankGlyphBuffer));
    }
    let (width, height, left, top) = form.as_ref().map(|form| (form.width, form.height, form.left, form.top)).absent(Absent::Empty, (1, 1, 0, 0));
    let bytes = wire::glyphmetrics_bytes(wire::GlyphMetrics { black: Size { width, height }, origin: Point { x: left, y: top }, advance: i64::from(advance) }).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(metrics), &bytes).or_unsupported(api, Gdi32Case::UnwritableGlyphMetrics)?;
    if filled {
        let mut bytes: Vec<u8> = form.iter().flat_map(|form| &form.rows).flat_map(|line| packed(line, shade, stride)).collect();
        bytes.resize(room, 0);
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &bytes).or_unsupported(api, Gdi32Case::UnwritableBitmap)?;
    }
    Ok(Reply::Return(u32::try_from(need).map_err(|_| unsupported(api, Gdi32Case::TooWide))?))
}

#[cfg(test)]
mod tests;
