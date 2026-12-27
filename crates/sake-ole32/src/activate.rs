//! クラスのオブジェクトの作成 (ole32 の `CoCreateInstance`)。
//!
//! sake が作れるクラスは、本体のものが [`Class::of`] の表に、葉の DLL のものがその定め ([`leaf::Class`]) に並ぶ。Windows に
//! どのクラスが登録されているかは機械ごとに違うので、表に無いクラスは「登録が無い」と答えずに止まる。
//!
//! 全て Windows 実機 (guest/comdsound.golden・guest/comgraph.golden・guest/taskbar.golden) で測った。
//! - COM を初期化していないスレッドは、クラスに関わらず CO_E_NOTINITIALIZED で出力先を NULL にする。プロセスで最初の
//!   CoCreateInstance のときだけ最後のエラーを 0 にし、他は変えない。
//! - 出力先の NULL は E_INVALIDARG で、最後のエラーは変えない。
//! - 進程内のサーバ (CLSCTX_INPROC_SERVER) を含まない文脈は REGDB_E_CLASSNOTREG、集約は CLASS_E_NOAGGREGATION、装置が
//!   答えない IID は E_NOINTERFACE で、どれも出力先を NULL にする。
//! - 出力先を書く答えの最後のエラーは、成功でも ERROR_SXS_KEY_NOT_FOUND (クラスを探す途中の名残)。
//!   quartz.dll のクラスは 0。CLSCTX_LOCAL_SERVER だけの文脈は ERROR_INVALID_PARAMETER。

use sake_num::{Absent, OrAbsent as _};

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Flags, Number, ValueType};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::cases::Ole32Case;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{Aggregation, Requests};
use sake::win::ole32::Ole32;
use sake::win::ole32::com::{CLASS_E_NOAGGREGATION, S_OK, com_out};

mod class;
pub(crate) use class::{Class, Context};
#[cfg(kani)]
use class::QuartzClass;
use class::{Found, Refusal, refusal};

#[cfg(kani)]
mod proofs;

/// クラスのオブジェクトの作成の関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CoCreateInstance", co_create_instance),
    api!(Ole32, "CoSetProxyBlanket", co_set_proxy_blanket),
];

/// CO_E_NOTINITIALIZED。
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
/// REGDB_E_CLASSNOTREG。
const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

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

/// WebBrowser の部品を、ゲストの中で動く C (guest/crt/sakeweb.c) に作らせる。
///
/// Windows 実機 (guest/webmake.golden) で測った: 部品のサーバは CoUninitialize で降ろされず、その後の最後のエラーは
/// クラスを載せていないときと同じ。
///
/// # 契約
/// - 拒む: 書けない出力先か、部品の DLL を置けなければ `End`
/// - 後: 出力先を NULL、最後のエラーを ERROR_SXS_KEY_NOT_FOUND にして、`iid` の口を `out` に置く関数を呼ぶ。その答えが CoCreateInstance の答え @test(sake::guests webmake::the_default_host_matches_windows) @test(sake::guests webhost::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
fn web_browser(ctx: &mut Ctx<'_, '_, Ole32>, iid: u32, out: u32) -> Result<Reply, End> {
    com_out(ctx.process(), ctx.env(), "CoCreateInstance", out, &[0; 4])?;
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    ctx.parts().1.deeds.mark(Class::WebBrowser.deed());
    let target = super::needs::web_browser_maker(ctx)?;
    Ok(Reply::Call(Callback { target, args: vec![Arg::Value(iid), Arg::Value(out)], then: Then::Result }))
}

/// 動作 `deed` で載るサーバのクラスを使ったことを覚える (一緒に読み込まれた DLL)。
///
/// # 契約
/// - 後: クラスを探したことと、`deed` をしたことになる @test(sake::guests commods::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Deed))]
fn served(ctx: &mut Ctx<'_, '_, Ole32>, deed: Deed) {
    ctx.parts().1.deeds.mark(Deed::ClassSearch);
    ctx.parts().1.deeds.mark(deed);
}

/// # 契約
/// - 拒む: 測っていない引数の組合せ、読めない GUID、sake が作り手を持たないクラス、書けない出力先なら `End`
/// - 後: 作る前に決まる拒みはその答えで、出力先があれば NULL を書く。他はクラスの作り手 (quartz.dll のクラスはゲストの中で動くその関数) がオブジェクトを作り、IID を答えなければ E_NOINTERFACE と NULL、答えれば S_OK とそのポインタ @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests comgraph::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Requests, (Va, Va, ValueType, Va, Va)) -> Result<Reply, End>)]
fn co_create_instance(ctx: &mut Ctx<'_, '_, Ole32>, mut requests: Requests<'_, '_>, (clsid, outer, context, iid, out): (Va, Va, ValueType, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CoCreateInstance";
    let thread = ctx.thread();
    let initialized = ctx.dll().co_init.initialized(thread);
    let refused = refusal(initialized, out.get() == 0, context.0, outer.get() != 0).map_err(|case| unsupported(API, case))?;
    let first = ctx.dll_mut().co_init.first_activation();
    let (answer, object, error) = match refused {
        Some(Refusal::NullOut) => return Ok(Reply::Return(Refusal::NullOut.answer())),
        Some(Refusal::NotInitialized) => (Refusal::NotInitialized.answer(), 0, first.then_some(WinError::SUCCESS)),
        Some(Refusal::NotRegistered(error)) => {
            if context.0 & 4 != 0 {
                let id = read_guid(ctx, API, clsid.get())?;
                super::classobj::refuse_proxy(ctx, API, &id, context.0)?;
            }
            // クラスを探すまでに載せる DLL は測っていない。
            ctx.parts().1.deeds.mark(Deed::Unmeasured);
            (REGDB_E_CLASSNOTREG, 0, Some(error))
        }
        aggregated @ (None | Some(Refusal::NoAggregation)) => {
            let id = read_guid(ctx, API, clsid.get())?;
            let wanted_instance = super::classobj::instance(iid.get(), out.get());
            if aggregated.is_none() {
                com_out(ctx.process(), ctx.env(), API, out.get(), &[0; 4])?;
                if let Some(reply) = super::classobj::take(ctx, API, &id, 0, 0, Some(wanted_instance))? {
                    return Ok(reply);
                }
                super::classobj::refuse_proxy(ctx, API, &id, context.0)?;
            }
            let class = Class::of(&id).map(Found::Own).or_else(|| ctx.core().leaves.class(&id).map(Found::Leaf));
            if class.is_none() && aggregated.is_none() && super::classobj::registered_once(ctx, &id) {
                com_out(ctx.process(), ctx.env(), API, out.get(), &[0; 4])?;
                ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
                return Ok(Reply::Return(REGDB_E_CLASSNOTREG));
            }
            let class = class.ok_or(unsupported(API, Ole32Case::UnknownClass))?;
            match (aggregated.map(|_| ()), class.aggregation()) {
                (Some(()), Aggregation::Refused) => {
                    ctx.parts().1.deeds.mark(Deed::Unmeasured);
                    (CLASS_E_NOAGGREGATION, 0, Some(WinError::SXS_KEY_NOT_FOUND))
                }
                (Some(()), Aggregation::Unmeasured) => return Err(unsupported(API, Ole32Case::UnmeasuredActivation)),
                (None, _) | (Some(()), Aggregation::Ignored) => {
                    let wanted = read_guid(ctx, API, iid.get())?;
                    let made = match class {
                        Found::Leaf(class) => requests.make(ctx, class, (API, wanted))?,
                        Found::Own(Class::WebBrowser) => return web_browser(ctx, iid.get(), out.get()),
                        Found::Own(Class::WbemLocator) => super::wmi::activate(ctx, API, wanted)?,
                        Found::Own(Class::TaskbarList) => super::taskbar::activate(ctx, API, wanted)?,
                        // 答えも出力先も最後のエラーも、quartz.dll が書く。
                        Found::Own(Class::Quartz(quartz)) => {
                            let target = super::needs::quartz_export(ctx, "CreateObject")?;
                            served(ctx, class.deed());
                            let args = [quartz.kind(), iid.get(), out.get()].map(Arg::Value).to_vec();
                            return Ok(Reply::Call(Callback { target, args, then: Then::Result }));
                        }
                    };
                    served(ctx, class.deed());
                    let (status, object) = made.map(|object| (S_OK, object)).absent(Absent::NotFound, (E_NOINTERFACE, 0));
                    (status, object, Some(WinError::SXS_KEY_NOT_FOUND))
                }
            }
        }
    };
    com_out(ctx.process(), ctx.env(), API, out.get(), &object.to_le_bytes())?;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(answer))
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
