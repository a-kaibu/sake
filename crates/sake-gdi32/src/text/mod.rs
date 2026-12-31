//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

pub mod font;
pub use sake_font::{design, sysface, ttf};
pub use sake_font::bytecode::Ppem;
use sake_font::{cleartype, strike};
pub mod fontfile;
pub(crate) mod draw;
pub(crate) use sake_gdi32_core::typeface::truetype;
pub use sake_gdi32_core::typeface::system;
#[cfg(test)]
pub(crate) mod system_tests;
pub mod extent;
pub(crate) use sake_gdi32_core::stockraster as raster;
pub(crate) mod rasters;
pub(crate) use sake_gdi32_core::typeface::sansserif;
pub(crate) mod widths;
pub(crate) mod extents;
pub(crate) mod tables;
pub mod shaping;
pub mod leading;
use crate::cases::Gdi32Case;
use crate::{Gdi, mapping::Mapped as _};
use sake_gdi32_core::typeface::wire;
use sake_gdi32_core::fonted;
use sake_gdi32_core::{ansispan, glyphoutline, outlinemetrics};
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

/// テキストの計測の関数。
pub static APIS: [Api; 9] = [
    api!(Gdi32, "GetTextMetricsA", narrow pure(lettered) textmetrics::get_text_metrics_a),
    api!(Gdi32, "GetTextMetricsW", pure(lettered) textmetrics::get_text_metrics_w),
    api!(Gdi32, "GetTextFaceA", narrow pure(lettered) textface::get_text_face_a),
    api!(Gdi32, "GetFontLanguageInfo", narrow pure(lettered) fontlanguage::get_font_language_info),
    api!(Gdi32, "GetTextExtentExPointA", pure(lettered) ansispan::get_text_extent_ex_point_a),
    api!(Gdi32, "GetGlyphOutlineA", narrow pure(lettered) glyphoutline::get_glyph_outline_a),
    api!(Gdi32, "GetGlyphOutlineW", narrow pure(lettered) glyphoutline::get_glyph_outline_w),
    api!(Gdi32, "GetOutlineTextMetricsA", narrow pure(lettered) outlinemetrics::get_outline_text_metrics_a),
    api!(Gdi32, "GetOutlineTextMetricsW", narrow pure(lettered) outlinemetrics::get_outline_text_metrics_w),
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
