//! コモンコントロールの初期化の表。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_comctl32_core::init::calls::{Registry, init_common_controls, init_common_controls_ex};
use sake_comctl32_core::version::dll_get_version;
use sake_winapi::guest::Guest;

use crate::Comctl32;

/// コモンコントロールの初期化の関数。
pub static APIS: [Api; 3] = [
    api!(Comctl32, "DllGetVersion", narrow pure(super::needs::guest) dll_get_version),
    api!(Comctl32, "InitCommonControls", pure(super::needs::stateless) init_common_controls),
    api!(Comctl32, "InitCommonControlsEx", pure(registry) init_common_controls_ex, loads Unmeasured),
];

/// InitCommonControlsEx の借りるもの。
fn registry<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Registry<'a> {
    let process = ctx.process();
    let (_, under, _, env) = ctx.layers();
    Registry { guest: Guest::new(env, process), registered: &mut under.user.local.common_controls }
}
