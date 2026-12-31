//! 寸法を測ったフォントの表 ([`sake_gdi32_core::measured`]) を、DC のハンドルで引く。

use sake::run::CodePage;
pub use sake_gdi32_core::measured::MeasuredFont;
use sake_gdi32_core::measured;
pub(super) use sake_gdi32_core::measured::find;

use crate::Gdi;

impl Gdi {
    /// DC `dc` に選んだフォントの測った答え。
    ///
    /// # 契約
    /// - 拒む: [`measured::selected`] の拒むもの
    /// - 後: [`measured::selected`] の答え @test(sake::guests dxfont::the_default_host_matches_windows)
    #[must_use]
    pub fn measured_font(&self, dc: u32, page: CodePage) -> Option<&'static MeasuredFont> {
        measured::selected(self, dc, page)
    }
}
