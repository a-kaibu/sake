//! `LoadIconWithScaleDown(モジュール, 名前, 幅, 高さ, 受け取り先)` (comctl32 6、序数 381)。
//!
//! Windows 実機 (guest/iconscale.golden) で測った決まり: 成功は S_OK で最後のエラーは 0。無い組は 0x80070715 と
//! ERROR_RESOURCE_TYPE_NOT_FOUND で、受け取り先は NULL。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Extent, Hinstance};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_user32::User;

use crate::Comctl32;
use crate::cases::Comctl32Case;

/// アイコンを縮めて読む関数。
pub static APIS: [Api; 1] = [api!(Comctl32, "LoadIconWithScaleDown", portable load_icon_with_scale_down)];

const API: &str = "LoadIconWithScaleDown";
/// S_OK。
const S_OK: u32 = 0;
/// 無い資源の HRESULT (HRESULT_FROM_WIN32(ERROR_RESOURCE_TYPE_NOT_FOUND))。
const NOT_FOUND: u32 = 0x8007_0715;

/// # 契約
/// - 拒む: 負の大きさ、[`sake_user32::scaledicon::load`] の拒むもの、書けない受け取り先は access violation の答え
/// - 後: 受け取り先に新しいアイコンを書いて S_OK (最後のエラーは 0)。無い組は NULL を書いて [`NOT_FOUND`] @test(sake::guests iconscale::the_default_host_matches_windows)
fn load_icon_with_scale_down(ctx: &mut Ctx<'_, '_, Comctl32>, (module, name, width, height, out): (Hinstance, Va, Extent, Extent, Va)) -> Result<Reply, End> {
    let (Ok(width), Ok(height)) = (u32::try_from(width.0), u32::try_from(height.0)) else {
        return Err(unsupported(API, Comctl32Case::IconSide));
    };
    let wide = ctx.view().is_wide();
    let loaded = match sake_user32::scaledicon::load(&mut ctx.on::<User>(), API, (module, name), Size { width, height })? {
        Ok(loaded) => loaded,
        Err(reply) => return Ok(reply),
    };
    let handle = u64::from(loaded.absent(Absent::NotFound, 0)).to_le_bytes();
    let bytes: &[u8] = if wide { &handle } else { &handle[..4] };
    if let Err(reply) = ctx.write_or_raise(out, bytes)? {
        return Ok(reply);
    }
    match loaded {
        Some(_) => ctx.fail(WinError::SUCCESS, S_OK),
        None => ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, NOT_FOUND),
    }
}
