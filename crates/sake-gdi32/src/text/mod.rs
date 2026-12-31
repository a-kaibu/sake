//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

pub mod font;
use sake_geom::{Point, Size};
pub use sake_font::{design, sysface, ttf};
pub use sake_font::bytecode::Ppem;
use sake::win::args::{DataLength, Hdc, Number};
use sake_font::{cleartype, strike};
pub mod fontfile;
pub(crate) mod outlinetm;
pub(crate) mod draw;
pub(crate) use sake_gdi32_core::typeface::truetype;
pub use sake_gdi32_core::typeface::system;
#[cfg(test)]
pub(crate) mod system_tests;
pub mod extent;
pub(crate) use sake_gdi32_core::stockraster as raster;
pub(crate) mod rasters;
pub(crate) use sake_gdi32_core::typeface::sansserif;
pub(crate) mod outline;
pub(crate) mod widths;
pub(crate) mod extents;
pub(crate) mod tables;
pub(crate) mod glyphform;
pub mod shaping;
pub mod leading;
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::{Gdi, mapping::Mapped as _};
use sake::win::abi::{self, Guest};
use sake_gdi32_core::typeface::wire;
use sake_gdi32_core::fonted;
use sake_gdi32_core::ansispan;
pub use sake_gdi32_core::ruler::default_height;
use sake_gdi32_core::{fontlanguage, textface, textmetrics};
use self::tables::lettered;
use sake_gdi32_core::textmetrics::system_longs;
pub mod measured;
pub(super) use sake_gdi32_core::typeface::metrics;
pub mod smooth;

use self::rasters::raster_of;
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
    api!(Gdi32, "GetTextExtentExPointA", pure(lettered) ansispan::get_text_extent_ex_point_a),
    api!(Gdi32, "GetGlyphOutlineA", get_glyph_outline_a),
];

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
