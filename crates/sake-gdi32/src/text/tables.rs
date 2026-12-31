//! フォントの表を答える関数の貸し出し ([`sake_gdi32_core::fonttables`])。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::args::Hdc;
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake_font::sysface::FontFile;
use sake_gdi32_core::fonttables::{self, Lettered};
use sake_gdi32_core::lettering::{self, Lettering};
use sake_gdi32_core::memfonts::Registered;
use sake_gdi32_core::state::DcState;
use sake_winapi::guest::Guest;

use super::font::Font;
use super::raster::Raster;
use crate::{Bitmap, Gdi, Hgdi, Life, Object};

pub use sake_gdi32_core::fonttables::Reshaped;
pub(super) use sake_gdi32_core::lettering::Source;

/// フォントの表の関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "GetFontData", narrow pure(lettered) fonttables::get_font_data),
    api!(Gdi32, "GetFontUnicodeRanges", narrow pure(lettered) fonttables::get_font_unicode_ranges),
    api!(Gdi32, "GetGlyphIndicesW", narrow pure(lettered) fonttables::get_glyph_indices_w),
    api!(Gdi32, "GetKerningPairsA", narrow pure(lettered) fonttables::get_kerning_pairs),
    api!(Gdi32, "GetKerningPairsW", narrow pure(lettered) fonttables::get_kerning_pairs),
    api!(Gdi32, "GetTextCharset", narrow pure(lettered) fonttables::get_text_charset),
    api!(Gdi32, "GetTextCharsetInfo", narrow pure(lettered) fonttables::get_text_charset_info),
    api!(Gdi32, "GetTextFaceW", narrow pure(lettered) fonttables::get_text_face_w),
];

/// 表の関数の借りるもの。
pub(super) fn lettered<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Lettered<'a> {
    let (process, code_page) = (ctx.core().process, ctx.core().code_page);
    let (gdi, _, _, env) = ctx.layers();
    Lettered { fonts: gdi, guest: Guest::new(env, process), code_page }
}

impl Lettering for Gdi {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        self.dc_ref(dc)
    }

    fn is_live(&self, handle: Hgdi) -> bool {
        self.get(handle).is_some()
    }

    fn font(&self, handle: Hgdi) -> Option<&Font> {
        if let Object::Font(logical, Life::Live) = self.get(handle)? { Some(logical) } else { None }
    }

    fn system_font(&self) -> Option<Hgdi> {
        self.stock(crate::SYSTEM_FONT)
    }

    fn registered(&self, id: u32) -> Option<&Registered> {
        self.registry.get(id)
    }

    fn files(&self) -> &[FontFile] {
        &self.system
    }

    fn raster(&self, font: Hgdi) -> Option<&Raster> {
        self.rasters.found().find(|(stock, _)| self.stock(stock.index()) == Some(font)).map(|(_, raster)| raster)
    }

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        Gdi::bitmap(self, handle)
    }

    fn used(&mut self, dc: Hgdi) {
        self.font_used(dc.0);
    }
}

/// `dc` に選んだフォントの表。
///
/// # 契約
/// - 拒む: [`lettering::source`] の拒むもの
/// - 後: フォントの中身と論理フォント @test(sake::guests texttable::the_default_host_matches_windows)
pub(super) fn source<'a>(ctx: &'a Ctx<'_, '_, Gdi>, api: &'static str, dc: u32) -> Result<Source<'a>, End> {
    lettering::source(ctx.dll(), dc).map_err(|halt| ended(api, halt))
}

impl Gdi {
    /// DC `dc` に選んだフォントが字形を置き換えると言う、文字の種類。
    ///
    /// # 契約
    /// - 拒む: [`fonttables::reshaped`] の拒むもの
    /// - 後: [`fonttables::reshaped`] の答え @test(sake::guests uspjoin::the_default_host_matches_windows)
    pub fn reshaped(&self, api: &'static str, dc: Hdc) -> Result<Reshaped, End> {
        fonttables::reshaped(self, dc.0).map_err(|halt| ended(api, halt))
    }
}
