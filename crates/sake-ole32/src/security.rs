//! `CoInitializeSecurity` の表の行と、状態を借りる所。処理は [`sake_ole32_core::security`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake_ole32_core::security::{Securing, co_initialize_security};

/// 安全性の関数。
pub static APIS: [Api; 1] = [
    api!(Ole32, "CoInitializeSecurity", narrow pure(securing) co_initialize_security),
];

/// `CoInitializeSecurity` が借りる状態。
fn securing<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Securing<'a> {
    let thread = ctx.thread();
    let ole32 = ctx.dll_mut();
    let initialized = ole32.co_init.initialized(thread);
    Securing { security: &mut ole32.security, initialized }
}
