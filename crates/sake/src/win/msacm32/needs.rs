//! msacm32 が他の DLL に頼むこと。

use crate::win::user32::icons;

/// 絵を持つ駆動部の HICON。仮想の駆動部の絵は、user32 の共有のアプリケーションの絵。
///
/// # 契約
/// - 後: 0 でない共有の HICON @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルは user32 の表の値 (渡すだけ)
#[flux_rs::spec(fn() -> u32)]
pub(super) fn driver_icon() -> u32 {
    icons::application_icon()
}
