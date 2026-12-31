//! 添えたファイルの点の文字のフォントの読み込み。

use sake::end::{End, Unsupported};
use sake::run::{CodePage, MachineFont};
use sake::win::gui::is_raster;

use super::raster::Rasters;

/// 添えた機械のフォント `fonts` のうちの点の文字のファイルから、`code_page` の Windows が標準のフォントに使うものを読む。
///
/// # 契約
/// - 拒む: 読めない .fon があれば `Unsupported::MachineFont` (ファイルの名前) @test(sake::guests stockfont::the_default_host_matches_windows)
/// - 後: [`Rasters::load`] の読むもの @test(sake::guests stockfont::the_default_host_matches_windows)
pub(crate) fn load(fonts: &[MachineFont<'_>], code_page: CodePage) -> Result<Rasters, End> {
    let mut files = Vec::new();
    for font in fonts {
        if is_raster(font) {
            files.push((font.name, font.bytes));
        }
    }
    Rasters::load(files.into_iter(), code_page).map_err(|name| End::Unsupported(Unsupported::MachineFont(name.to_owned())))
}
