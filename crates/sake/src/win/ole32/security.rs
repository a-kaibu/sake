//! `CoInitializeSecurity`。引数の確かめと状態は [`sake_ole32_core::security`]。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::Reserved;
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::Ole32;
use crate::word_args;
use sake_ole32_core::security::Request;

/// 安全性の関数。
pub static APIS: [Api; 1] = [
    api!(Ole32, "CoInitializeSecurity", co_initialize_security),
];

word_args! {
    i32, u32::cast_signed;
    /// 認証の口の数 (cAuthSvc、-1 は既定に任せる)。
    AuthServices,
}

word_args! {
    u32, std::convert::identity;
    /// 認証の段 (RPC_C_AUTHN_LEVEL)。
    AuthnLevel,
    /// なりすましの段 (RPC_C_IMP_LEVEL)。
    ImpersonationLevel,
    /// 安全性の能力の旗 (EOLE_AUTHENTICATION_CAPABILITIES)。
    Capabilities,
}

/// CO_E_NOTINITIALIZED。
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;

/// `CoInitializeSecurity(記述子, 口の数, 口の列, 予約, 認証の段, なりすましの段, 認証の列, 能力, 予約)`。
///
/// # 契約
/// - 拒む: NULL でない記述子、口の数が 0 より大きく口の列がある呼び出しは `Unsupported`
/// - 後: COM を初期化していなければ CO_E_NOTINITIALIZED (最後のエラーは変えない)。他は [`Security::initialize`] の答え @test(sake::guests comerrs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を進めた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
///
/// [`Security::initialize`]: sake_ole32_core::security::Security::initialize
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, AuthServices, Va, Reserved, AuthnLevel, ImpersonationLevel, Va, Capabilities, Reserved)) -> Result<Reply, End>)]
fn co_initialize_security(ctx: &mut Ctx<'_, '_, Ole32>, (descriptor, AuthServices(count), services, Reserved(reserved), level, impersonation, _list, capabilities, Reserved(reserved_last)): (Va, AuthServices, Va, Reserved, AuthnLevel, ImpersonationLevel, Va, Capabilities, Reserved)) -> Result<Reply, End> {
    const API: &str = "CoInitializeSecurity";
    let thread = ctx.thread();
    if !ctx.dll().co_init.initialized(thread) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    if descriptor.get() != 0 {
        return Err(unsupported(API, Ole32Case::SecurityDescriptor));
    }
    if count > 0 && services.get() != 0 {
        return Err(unsupported(API, Ole32Case::SecurityServices));
    }
    let request = Request { count, level: level.0, impersonation: impersonation.0, capabilities: capabilities.0, reserved: reserved != 0 || reserved_last != 0 };
    let answer = ctx.dll_mut().security.initialize(request);
    if let Some(error) = answer.last_error {
        ctx.set_last_error(if error == 0 { WinError::SUCCESS } else { WinError::MOD_NOT_FOUND })?;
    }
    Ok(Reply::Return(answer.result))
}
