//! COM の初期化と、その終わりの表の行。処理と測った決まりは [`sake_ole32_core::coinit`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::coinit::entering;
use sake::win::ole32::registry::registry;
use sake::win::step::Guest;
use sake_ole32_core::coinit::calls::{co_initialize, co_initialize_ex, ole_initialize};
use sake_ole32_core::coinit::leave::{CoUninitialize, OleUninitialize};
use sake_ole32_core::serial::{Serial, co_create_guid};

use crate::porter::Porter;

/// COM の初期化の関数。
pub static APIS: [Api; 6] = [
    api!(Ole32, "CoInitialize", pure(entering::<Ole32>) co_initialize),
    api!(Ole32, "CoInitializeEx", pure(entering::<Ole32>) co_initialize_ex),
    api!(Ole32, "CoUninitialize", step(registry, via Porter) CoUninitialize),
    api!(Ole32, "OleInitialize", pure(entering::<Ole32>) ole_initialize),
    api!(Ole32, "OleUninitialize", step(registry, via Porter) OleUninitialize),
    api!(Ole32, "CoCreateGuid", pure(serial) co_create_guid, loads Guid),
];

/// `CoCreateGuid` が借りる状態。
fn serial<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Serial<'a> {
    let process = ctx.process();
    let (ole32, _, env) = ctx.neighbours();
    Serial { guest: Guest::new(env, process), made: &mut ole32.co_init.guids }
}
