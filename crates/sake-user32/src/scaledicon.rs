//! 資源のアイコンを指定の大きさで読む (comctl32 6 の LoadIconWithScaleDown の user32 の側)。規則は [`sake_user32_core::iconres::sized`]。

use sake::end::End;
use sake::guest::Va;
use sake::pe::Key;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hinstance;
use sake::win::ctx::Ctx;
use sake_geom::Size;
use sake_user32_core::iconres::{Icons as _, Wanted, choose, sized};

use super::User;
use super::rescursor::{table_bytes, wide_resource_key};
use crate::cases::User32Case;

/// RT_ICON。
const RT_ICON: u16 = 3;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;

/// モジュール `module` の資源 `name` のアイコンの組から、大きさ `size` の新しい (呼んだ側が壊す) アイコンを作る。
///
/// # 契約
/// - 拒む: NULL のモジュール (システムのアイコン)、[`choose`] と [`sized`] の拒むもの、組の指す像の無いモジュール、尽きたハンドル
/// - 後: アイコンのハンドル、無い組なら `None`。名前を読めなければ access violation の答え @test(sake::guests iconscale::the_default_host_matches_windows)
pub fn load(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (module, name): (Hinstance, Va), size: Size<u32>) -> Result<Result<Option<u32>, Reply>, End> {
    let refuse = |case| unsupported(api, case);
    if module.0 == 0 {
        return Err(refuse(User32Case::CursorImageForm));
    }
    let (module, key) = match wide_resource_key(ctx, api, (module, name))? {
        Ok(found) => found,
        Err(reply) => return Ok(Err(reply)),
    };
    let wide = ctx.view().is_wide();
    let (_, core, env) = ctx.parts();
    let Some((_, group)) = table_bytes(core, env, api, module, RT_GROUP_ICON, &key)? else { return Ok(Ok(None)) };
    let chosen = choose(&group, size).map_err(refuse)?;
    let (_, image) = table_bytes(core, env, api, module, RT_ICON, &Key::Id(chosen.id))?.ok_or_else(|| refuse(User32Case::CursorImageForm))?;
    let made = sized(&image, chosen, Wanted { size, wide }).map_err(refuse)?;
    let handle = ctx.dll_mut().cursors.keep(true, made).ok_or_else(|| refuse(User32Case::CursorHandlesExhausted))?;
    Ok(Ok(Some(handle)))
}
