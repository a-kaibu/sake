//! x3daudio1_7.dll の X3DAudio の関数の表。処理は [`sake_media_core::x3daudio::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake_media_core::x3daudio::calls::{Calculate, Initialize, X3d};

use super::X3daudio;

/// 実装している x3daudio1_7 の X3DAudio の関数。
pub static APIS: [Api; 2] = [
    api!(X3daudio1_7, "X3DAudioInitialize", cdecl portable step(x3d) Initialize<false>),
    api!(X3daudio1_7, "X3DAudioCalculate", cdecl portable step(x3d) Calculate<false>),
];

/// X3DAudio の関数の借りる状態。
pub(crate) fn x3d<'a>(ctx: &'a mut Ctx<'_, '_, X3daudio>) -> X3d<'a> {
    let (_, guest, cpu) = thread::with_memory(ctx);
    X3d { guest, cpu }
}
