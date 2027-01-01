//! winmm の MCI の装置の番号の関数 (`mciGetDeviceID`)。命令は [`sake_winmm_core::send`]。
//! (`mciGetDeviceIDA`・`mciGetDeviceIDW`)。
//!
//! 装置は WAVE ([`super::mciwave`]) と動画 ([`super::mcimovie`])。番号は両方で分け合い、最も小さい空いている数を使う。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;

use super::Winmm;
use sake_winmm_core::mci::{Naming, mci_get_device_id_a, mci_get_device_id_w};

/// 装置の番号の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciGetDeviceIDA", pure(naming) mci_get_device_id_a, loads Unmeasured),
    api!(Winmm, "mciGetDeviceIDW", pure(naming) mci_get_device_id_w, loads Unmeasured),
];


/// 装置を探す関数の借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Naming<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (winmm, core, env) = ctx.parts();
    Naming { guest: sake::win::step::Guest::new(env, process), devices: &winmm.decks, thread, code_page: core.code_page }
}

pub use sake_winmm_core::table::Mci;





