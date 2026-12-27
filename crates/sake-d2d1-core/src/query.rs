//! 装置と装置の文脈に尋ねる値の判定。guest/d2dquery.golden で測った。

#[cfg(test)]
mod tests;

/// ビットマップにできる DXGI_FORMAT。
const FORMATS: [u32; 15] = [2, 10, 11, 24, 28, 29, 49, 61, 65, 71, 74, 77, 87, 88, 91];
/// 最後の D2D1_BUFFER_PRECISION (32 ビットの浮動小数)。0 は決めていない精度。
const LAST_PRECISION: u32 = 5;

/// ID2D1DeviceContext::IsDxgiFormatSupported の答え。
///
/// # 契約
/// - 後: 測った 15 の形式なら `true` @test(sake_d2d1_core::query::tests::only_listed_formats_and_precisions) @test(sake::guests d2dquery::the_default_host_matches_windows)
#[must_use]
pub fn format_supported(format: u32) -> bool {
    FORMATS.contains(&format)
}

/// ID2D1DeviceContext::IsBufferPrecisionSupported の答え。
///
/// # 契約
/// - 後: 1 から 5 なら `true` @test(sake_d2d1_core::query::tests::only_listed_formats_and_precisions) @test(sake::guests d2dquery::the_default_host_matches_windows)
#[must_use]
pub const fn precision_supported(precision: u32) -> bool {
    precision >= 1 && precision <= LAST_PRECISION
}

/// 描き方 (D2D1_RENDERING_CONTROLS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Controls {
    /// D2D1_BUFFER_PRECISION。
    pub precision: u32,
    /// 升の幅。
    pub width: u32,
    /// 升の高さ。
    pub height: u32,
}

impl Controls {
    /// 初めの描き方: 決めていない精度と、1024 x 1024 画素の升。
    pub const FIRST: Controls = Controls { precision: 0, width: 1024, height: 1024 };

    /// SetRenderingControls で `asked` を頼んだ後の描き方。
    ///
    /// # 契約
    /// - 後: 精度が 5 より大きいか、升の幅か高さが 0 なら変わらず、他は `asked` @test(sake_d2d1_core::query::tests::bad_controls_change_nothing) @test(sake::guests d2dquery::the_default_host_matches_windows)
    #[must_use]
    pub const fn set(self, asked: Controls) -> Controls {
        if asked.precision > LAST_PRECISION || asked.width == 0 || asked.height == 0 { self } else { asked }
    }
}
