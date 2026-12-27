//! DC に選んだ書体の tmHeight と tmInternalLeading (comctl32 の帯の高さ)。

use super::*;

/// DC `dc` の選んだ書体の (tmHeight, tmInternalLeading)。
///
/// # 契約
/// - 拒む: DC でないハンドル、メモリの書体でも機械の書体でもない書体、大きさの決まらない書体、[`system::metrics`] の拒むものなら `End`
/// - 後: GetTextMetricsA の tmHeight と tmInternalLeading @test(sake::guests statuspaint::the_default_host_matches_windows)
pub fn tall_and_leading(gdi: &Gdi, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    let narrow = |value: i64| i32::try_from(value).map_err(|_| unsupported(api, Gdi32Case::TooWide));
    if let Some((ttf, logical)) = memfont_of(gdi, TextDc::new(gdi, api, dc)?) {
        let [height, _, _, internal, ..] = truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
        return Ok((narrow(height)?, narrow(internal)?));
    }
    if let Some((face, logical)) = sysfont_of(gdi, TextDc::new(gdi, api, dc)?) {
        let found = system::metrics(&gdi.system, face, logical).map_err(|error| system_error(api, error))?;
        return Ok((i32::from(found.height), i32::from(found.internal)));
    }
    Err(unsupported(api, Gdi32Case::NonDefaultFont))
}
