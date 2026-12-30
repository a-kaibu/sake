//! msacm32 が他の DLL に頼むこと。

use super::Msacm32;
use sake::guest::le_bytes;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::wide;
use sake_kernel32_core::ctype;
use sake_user32::icons;

/// 絵を持つ駆動部の HICON。仮想の駆動部の絵は、user32 の共有のアプリケーションの絵。
///
/// # 契約
/// - 後: 0 でない共有の HICON @test(sake::guests dxsound::the_default_host_matches_windows)
pub(super) fn driver_icon() -> u32 {
    icons::application_icon()
}

/// 基底が `module` のモジュールの道筋の、小文字の UTF-16 の並び。
///
/// # 契約
/// - 拒む: 読み込んだモジュールでないか、道筋を UTF-16 に直せなければ `None`
/// - 後: 終わりの 0 までのバイト @test(sake::guests acmuser::the_default_host_matches_windows)
pub(super) fn module_alias(ctx: &Ctx<'_, '_, Msacm32>, module: u32) -> Option<Vec<u8>> {
    let win = ctx.view();
    let mut units = wide(win.module_path(module)?, win.core.code_page)?;
    for unit in &mut units {
        *unit = ctype::lower(*unit);
    }
    units.push(0);
    Some(le_bytes(&units))
}
