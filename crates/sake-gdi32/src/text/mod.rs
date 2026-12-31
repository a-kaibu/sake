//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

pub mod font;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
pub use sake_font::{design, sysface, ttf};
pub use sake_font::bytecode::Ppem;
use sake::win::args::{DataLength, Extent, Hdc, Number};
use sake_font::{cleartype, strike};
pub mod fontfile;
pub(crate) mod outlinetm;
pub(crate) mod draw;
pub(crate) use sake_gdi32_core::typeface::truetype;
mod codes;
pub use sake_gdi32_core::typeface::system;
#[cfg(test)]
pub(crate) mod system_tests;
pub mod extent;
pub(crate) use sake_gdi32_core::stockraster as raster;
pub(crate) mod rasters;
pub(crate) use sake_gdi32_core::typeface::{control, linked, sansserif};
pub(crate) mod outline;
pub(crate) mod widths;
pub(crate) mod extents;
pub(crate) mod tables;
pub(crate) mod glyphform;
pub mod shaping;
pub mod leading;
use sake::run::CodePage;
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::{Gdi, mapping::Mapped as _};
use sake::win::abi::{self, Guest};
use super::api::dc_ref_of;
use sake_gdi32_core::typeface::wire;
use sake_gdi32_core::fonted;
use sake_gdi32_core::{fontlanguage, textface, textmetrics};
use self::tables::lettered;
use sake_gdi32_core::textmetrics::system_longs;
use sake_gdi32_core::typeface::encoding;
pub mod measured;
pub(super) use sake_gdi32_core::typeface::metrics;
pub mod smooth;

use self::{codes::{system_advance, system_codes}, rasters::raster_of};
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;

/// テキストの計測の関数。
pub static APIS: [Api; 6] = [
    api!(Gdi32, "GetTextMetricsA", narrow pure(lettered) textmetrics::get_text_metrics_a),
    api!(Gdi32, "GetTextMetricsW", pure(lettered) textmetrics::get_text_metrics_w),
    api!(Gdi32, "GetTextFaceA", narrow pure(lettered) textface::get_text_face_a),
    api!(Gdi32, "GetFontLanguageInfo", narrow pure(lettered) fontlanguage::get_font_language_info),
    api!(Gdi32, "GetTextExtentExPointA", portable get_text_extent_ex_point_a),
    api!(Gdi32, "GetGlyphOutlineA", get_glyph_outline_a),
];

/// 既定のフォントの文字の高さ (tmHeight)。点の文字のファイルを添えていなくても決まる。
///
/// # 契約
/// - 後: 932 のプロセスは 18、1252 のプロセスは 16 @test(sake::guests japan::gditext::the_japanese_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
#[must_use]
pub const fn default_height(code_page: CodePage) -> i32 {
    match code_page {
        CodePage::Japanese => metrics::HEIGHT.cast_signed(),
        CodePage::Western => 16,
    }
}

/// 字を測るか描ける DC。写像が平行移動でない DC の字は、論理の単位の寸法を持たないので作れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TextDc(u32);

impl TextDc {
    /// # 契約
    /// - 拒む: 伸縮・裏返し・世界の変換のある DC なら `Unsupported`
    /// - 後: それ以外のハンドル (NULL と DC でないものを含む) はそのまま持つ @test(sake::guests gdixform::the_default_host_matches_windows)
    pub(super) fn new(gdi: &Gdi, api: &'static str, dc: u32) -> Result<Self, End> {
        match gdi.dc_ref(crate::Hgdi(dc)) {
            Some(state) => state.shift(api).map(|_| Self(dc)),
            None => Ok(Self(dc)),
        }
    }

    /// DC のハンドル。
    pub(super) const fn handle(self) -> u32 {
        self.0
    }
}

/// DC に選んだフォントがメモリのフォントなら、(読んだフォントと論理フォント) の参照。
///
/// # 契約
/// - 後: メモリのフォントに対応づいていれば参照、なければ (NULL の DC も) `None` @test(sake::guests gdifont::the_default_host_matches_windows)
pub(super) fn memfont_of(gdi: &Gdi, dc: TextDc) -> Option<(&super::text::ttf::Ttf, &super::text::font::Font)> {
    fonted::memfont(gdi, dc.handle())
}

/// DC に選んだフォントが機械のフォントの面に結ぶなら、(面と論理フォント)。
///
/// # 契約
/// - 後: 機械のフォントの面に結ぶ生きたフォントなら面と論理フォント、なければ (NULL の DC も) `None` @test(sake::guests sysfont::the_default_host_matches_windows)
pub(super) fn sysfont_of(gdi: &Gdi, dc: TextDc) -> Option<(system::SystemFace, &font::Font)> {
    fonted::system_face(gdi, dc.handle())
}

fn sans_serif_of(gdi: &Gdi, dc: u32) -> Option<&font::Font> {
    fonted::sans_serif(gdi, dc)
}

/// 機械のフォントの寸法を引けない理由を API の拒否にする。
///
/// # 契約
/// - 後: 面が無いなら内部の不変条件の違反、大きさが決まらないなら FontSizeUndetermined、文字が無いなら UnmeasuredCharacter、
///   描けない輪郭なら GlyphNotScanConvertible、他は UnmeasuredSystemFont @test(sake::guests sysfont::the_default_host_matches_windows)
pub(super) fn system_error(api: &'static str, error: system::SystemError) -> End {
    sake::win::step::ended(api, sake_gdi32_core::lettering::system_halt(error))
}

/// 既定のフォントが選ばれているか。
fn default_font(gdi: &Gdi, api: &'static str, dc: TextDc) -> Result<(), End> {
    fonted::default_font(gdi, dc.handle()).map_err(|halt| sake::win::step::ended(api, halt))
}

/// メモリフォントの計測を止めた理由を API の拒否にする。
fn memfont_error(api: &'static str, error: metrics::MemfontError) -> End {
    sake::win::step::ended(api, fonted::memfont_halt(error))
}

/// 出力先に `bytes` を書いて TRUE を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: `out` に `bytes` を書いて TRUE @test(sake::guests gditext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, &[u8]) -> Result<Reply, End>)]
fn written_true(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, out: u32, bytes: &[u8]) -> Result<Reply, End> {
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(1))
}

/// 点の文字のフォントで並べた文字列の、バイトごとの終わりの位置 (2 バイトの字は両方のバイトに同じ値)。
///
/// # 契約
/// - 拒む: 位置が溢れれば `TooWide`、[`raster::Raster::steps`] の拒む字なら、その場合
/// - 後: 字ごとの [`draw::laid::spaced`] の進みの和 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
fn raster_ends(font: &raster::Raster, api: &'static str, text: &[u8], extra: i32) -> Result<Vec<i64>, End> {
    let mut ends = Vec::with_capacity(text.len());
    let mut end = sake_gdi32_core::runs::Pen::default();
    for (step, bytes) in font.steps(text, extra != 0).map_err(|case| unsupported(api, case))? {
        end = end.forward(sake_gdi32_core::typeset::Spacing { width: step, extra: i64::from(extra) }).ok_or(unsupported(api, Gdi32Case::TooWide))?;
        ends.extend(core::iter::repeat_n(end.0, bytes));
    }
    Ok(ends)
}

/// 測る文字列 `text` の `len` バイト。
///
/// # 契約
/// - 拒む: 負の長さか、読めない文字列なら `End`
/// - 後: 文字列のバイト (長さ 0 なら番地を読まずに空) @test(sake::guests gditext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 文字列を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u8>, End> {
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。fit が NULL でなければ最大の幅に収まるバイト数を `fit` に、各バイトまでの累積の幅 (2 バイト文字は両バイトに同じ値) を収まる分だけ `partial` に。fit が NULL なら最大の幅は無視する。文字列全体の幅と高さを `size` に書いて TRUE。fit と partial は NULL でもよい。size が NULL なら FALSE。1252 の SYSTEM_FONT は、負の最大の幅を限りの無い幅と読む。空でない文字列なら最後のエラーを 0 にする @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests westfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Reply, End>)]
fn get_text_extent_ex_point_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, maxwidth, fit, partial, size): (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentExPointA";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let raster = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).is_some();
    if !raster && memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).is_none() {
        default_font(ctx.dll(), API, TextDc::new(ctx.dll(), API, dc.0)?)?;
    }
    if size.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let text = read_text(ctx, API, text.get(), len.0)?;
    if !text.is_empty() {
        ctx.dll_mut().text_used(dc.0, smooth::bytes_trace(&text));
    }
    let endless = maxwidth.0 < 0 && raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).is_some_and(raster::Raster::is_western_system);
    let cumulative = fit.get() != 0 || partial.get() != 0;
    let (total, height, widths) = if let Some((ttf, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let extra = i64::from(dc_ref_of(ctx.dll(), API, dc.0)?.attributes.extra());
        let measured = metrics::measure_memfont(ttf, logical, &text, extra, cumulative).map_err(|error| memfont_error(API, error))?;
        let m = super::text::truetype::metrics(ttf, logical).ok_or(unsupported(API, Gdi32Case::FontSizeUndetermined))?;
        (measured.width, m.first().copied().absent(Absent::Empty, 0), measured.cumulative_by_byte)
    } else if let Some(font) = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let ends = raster_ends(font, API, &text, dc_ref_of(ctx.dll(), API, dc.0)?.attributes.extra())?;
        let [height, ..] = font.longs;
        (ends.last().copied().absent(Absent::Empty, 0), height, ends)
    } else {
        let measured = metrics::measure_system(&text, cumulative).ok_or(unsupported(API, Gdi32Case::ControlCharacter))?;
        (i64::from(measured.width.cast_signed()), i64::from(metrics::HEIGHT), measured.cumulative_by_byte)
    };
    let fitted = if fit.get() == 0 || endless {
        len.0
    } else {
        u32::try_from(sake_gdi32_core::runs::fitting(&widths, maxwidth.0)).map_err(|_| unsupported(API, Gdi32Case::TooWide))?
    };
    if fit.get() != 0 && abi::write_bytes(ctx.core().process, ctx.env(), fit, &fitted.to_le_bytes()).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    if partial.get() != 0 {
        let mut bytes = Vec::new();
        for value in widths.iter().take(sake::guest::host_len(fitted)) {
            bytes.extend_from_slice(&i32::try_from(*value).map_err(|_| unsupported(API, Gdi32Case::TooWide))?.to_le_bytes());
        }
        abi::write_bytes(ctx.core().process, ctx.env(), partial, &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    }
    let long = |value: i64| i32::try_from(value).map_err(|_| unsupported(API, Gdi32Case::TooWide));
    let size_bytes = wire::size_bytes(Size { width: long(total)?, height: if len.0 == 0 { 0 } else { long(height)? } });
    abi::write_bytes(ctx.core().process, ctx.env(), size, &size_bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    if !text.is_empty() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(1))
}

/// GetGlyphOutlineA: グリフのアウトライン (GGO_BITMAP ではビットマップ)。
///
/// # 契約
/// - 拒む: GGO_BITMAP でない形式、メモリのフォントでないフォント、ASCII 外の文字、走査変換できないグリフ、書けない出力先なら `End`
/// - 後: 必要なバイト数を返す。バッファが足りればビットマップを、gm が NULL でなければ GLYPHMETRICS を書く @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_glyph_outline_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, ch, format, gm, size, buf, matrix): (Hdc, Number, Number, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetGlyphOutlineA";
    ctx.dll_mut().font_used(dc.0);
    let Some((font, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) else {
        let code_page = ctx.core().code_page;
        let charset = match sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
            Some((face, logical)) => system::charset(logical.charset(), face.code_page).ok_or(unsupported(API, Gdi32Case::UnmeasuredSystemFont))?,
            None => system::dialog_charset(code_page),
        };
        let Some(code) = system::Spelled::of(ch.0, charset).code(charset) else {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        };
        return glyphform::answered(ctx, API, glyphform::Code::Letter(code), glyphform::Asked { dc: dc.0, format: format.0, metrics: gm.get(), size: size.0, buffer: buf.get(), matrix: matrix.get() });
    };
    if format.0 != 1 {
        return Err(unsupported(API, Gdi32Case::OtherGlyphFormat));
    }
    if ch.0 > 0xFF {
        return Err(unsupported(API, Gdi32Case::NonAsciiCharacter));
    }
    let Some(outline) = super::text::truetype::glyph_outline(font, logical, ch.0) else {
        return Err(unsupported(API, Gdi32Case::GlyphNotScanConvertible));
    };
    let super::text::truetype::Outline { need, bx, by, ox, oy, inc, bits } = outline;
    let need = u32::try_from(need).map_err(|_| unsupported(API, Gdi32Case::TooWide))?;
    let gmb = wire::glyphmetrics_bytes(wire::GlyphMetrics { black: Size { width: bx, height: by }, origin: Point { x: ox, y: oy }, advance: inc }).ok_or(unsupported(API, Gdi32Case::TooWide))?;
    if gm.get() != 0 && abi::write_bytes(ctx.core().process, ctx.env(), gm, &gmb).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableGlyphMetrics));
    }
    if buf.get() != 0 && size.0 >= need && !bits.is_empty() && abi::write_bytes(ctx.core().process, ctx.env(), buf, &bits).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableBitmap));
    }
    ctx.fail(WinError::SUCCESS, need)
}
