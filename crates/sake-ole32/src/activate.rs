//! クラスのオブジェクトの作成の表の行 (処理は [`sake_ole32_core::activate`]) と、代理の権利 (`CoSetProxyBlanket`)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Flags, Number};
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;
use sake::win::ole32::com::S_OK;
use sake::win::ole32::registry::registry;
use sake_ole32_core::activate::CoCreateInstance;

use crate::porter::Porter;

/// クラスのオブジェクトの作成の関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CoCreateInstance", narrow step(registry, via Porter) CoCreateInstance),
    api!(Ole32, "CoSetProxyBlanket", co_set_proxy_blanket),
];

/// ゲストのメモリの GUID の 16 バイト。
///
/// # 契約
/// - 拒む: 読めない番地は `Unsupported`
/// - 後: `addr` からの 16 バイト @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<[u8; 16], End>)]
pub(crate) fn read_guid(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, addr: u32) -> Result<[u8; 16], End> {
    let mut bytes = [0u8; 16];
    match abi::read_into(ctx.process(), ctx.env(), Va::new(addr), &mut bytes).or_fault()? {
        Ok(()) => Ok(bytes),
        Err(_) => Err(unsupported(api, Ole32Case::UnreadableGuid)),
    }
}

/// RPC_C_AUTHN_WINNT。
const AUTHENTICATION_NTLM: u32 = 10;
/// RPC_C_AUTHN_LEVEL_CALL と RPC_C_IMP_LEVEL_IMPERSONATE (どちらも 3)。
const LEVEL: u32 = 3;

/// 代理の呼び出しの権利を置く。
///
/// # 契約
/// - 拒む: WMI の接続でない代理、測った引数 (RPC_C_AUTHN_WINNT・0・NULL・3・3・NULL・0) の他なら `End`
/// - 後: S_OK で、最後のエラーは何度目でも ERROR_NO_TOKEN @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Number, Number, Va, Number, Number, Va, Flags)) -> Result<Reply, End>)]
fn co_set_proxy_blanket(ctx: &mut Ctx<'_, '_, Ole32>, (proxy, service, authorization, principal, level, impersonation, identity, capabilities): (ComObject, Number, Number, Va, Number, Number, Va, Flags)) -> Result<Reply, End> {
    let settings = [service.0, authorization.0, principal.get(), level.0, impersonation.0, identity.get(), capabilities.0];
    if settings != [AUTHENTICATION_NTLM, 0, 0, LEVEL, LEVEL, 0, 0] || !super::wmi::is_connection(ctx, proxy.0) {
        return Err(unsupported("CoSetProxyBlanket", Ole32Case::OtherBlanket));
    }
    ctx.set_last_error(WinError::NO_TOKEN)?;
    Ok(Reply::Return(S_OK))
}
