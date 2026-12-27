//! クラスオブジェクトの登録・取り消し・取得の API。

use sake::win::ole32::classobj::{After, Revocation, Step};
use sake_ole32_core::classes::{Check, Terms, check};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Flags, Number, ValueType};
use sake::win::callback::Then;
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;
use sake::win::ole32::com::{S_OK, com_out};
use crate::activate::{Context, read_guid};
use sake::win::ole32::object::{Method, call};
use super::{CO_E_NOTINITIALIZED, E_INVALIDARG, IID_AGILE, REGDB_E_CLASSNOTREG, probe, refuse_proxy, registered_once, revoke, take};

/// `CoRegisterClassObject(クラス, オブジェクト, 文脈, 旗, クッキー)`。
///
/// # 契約
/// - 拒む: 測っていない文脈と旗、登録と別のスレッド、書けない出力先は `Unsupported`
/// - 後: 冒頭の規則 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 登録した後で止まる
pub(super) fn co_register_class_object(ctx: &mut Ctx<'_, '_, Ole32>, (clsid, object, context, flags, cookie): (Va, Va, ValueType, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "CoRegisterClassObject";
    let thread = ctx.thread();
    let missing = object.get() == 0 || cookie.get() == 0;
    if !ctx.dll().co_init.initialized(thread) {
        return if missing { Err(unsupported(API, Ole32Case::ClassArguments)) } else { Ok(Reply::Return(CO_E_NOTINITIALIZED)) };
    }
    if cookie.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    com_out(ctx.process(), ctx.env(), API, cookie.get(), &[0; 4])?;
    if missing {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let terms = Terms { context: context.0, flags: flags.0 };
    match check(terms) {
        Check::Refuse => Ok(Reply::Return(E_INVALIDARG)),
        Check::Unmeasured => Err(unsupported(API, Ole32Case::ClassArguments)),
        Check::Agile => probe(ctx, object.get(), IID_AGILE, Step::Agile { object: object.get(), marshal: false }),
        Check::Accept => {
            let class = read_guid(ctx, API, clsid.get())?;
            if !ctx.dll().classes.open_to(thread) {
                return Err(unsupported(API, Ole32Case::ClassOtherThread));
            }
            let classes = &mut ctx.dll_mut().classes;
            classes.owner = Some(thread);
            let issued = classes.table.register(class, object.get(), terms).ok_or(unsupported(API, Ole32Case::InitCountExhausted))?;
            com_out(ctx.process(), ctx.env(), API, cookie.get(), &issued.to_le_bytes())?;
            call(ctx, object.get(), Method::Keep, Vec::new(), Then::Value(S_OK))
        }
    }
}

/// `CoRevokeClassObject(クッキー)`。
///
/// # 契約
/// - 拒む: 登録と別のスレッドは `Unsupported`
/// - 後: 冒頭の規則 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 登録を消した後で止まる
pub(super) fn co_revoke_class_object(ctx: &mut Ctx<'_, '_, Ole32>, (cookie,): (Number,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    if !ctx.dll().co_init.initialized(thread) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    if !ctx.dll().classes.open_to(thread) {
        return Err(unsupported("CoRevokeClassObject", Ole32Case::ClassOtherThread));
    }
    match ctx.dll_mut().classes.table.revoke(cookie.0) {
        Some(object) => revoke(ctx, Box::new(Revocation { object, later: Vec::new(), after: After::Answer })),
        None => Ok(Reply::Return(S_OK)),
    }
}

/// `CoSuspendClassObjects()` と `CoResumeClassObjects()`。止まるのはほかのプロセスからの要求だけで、sake にほかのプロセスへの登録の
/// 取り出しは無いので、どちらも S_OK を返すだけ。
pub(super) const fn class_objects_gate(_ctx: &mut Ctx<'_, '_, Ole32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(S_OK))
}

/// `CoGetClassObject(クラス, 文脈, サーバ, IID, 出力先)`。
///
/// # 契約
/// - 拒む: サーバの指定、NULL の出力先、測っていない文脈、登録したことのないクラス、代理を通る要求は `Unsupported`
/// - 後: 冒頭の規則 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まる
pub(super) fn co_get_class_object(ctx: &mut Ctx<'_, '_, Ole32>, (clsid, context, server, iid, out): (Va, ValueType, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CoGetClassObject";
    let thread = ctx.thread();
    let initialized = ctx.dll().co_init.initialized(thread);
    let first = ctx.dll_mut().co_init.first_activation();
    if server.get() != 0 || out.get() == 0 {
        return Err(unsupported(API, Ole32Case::ClassArguments));
    }
    com_out(ctx.process(), ctx.env(), API, out.get(), &[0; 4])?;
    if !initialized {
        if first {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    let class = read_guid(ctx, API, clsid.get())?;
    let error = match Context::of(context.0).ok_or(unsupported(API, Ole32Case::ClassArguments))? {
        Context::NoServer => WinError::SXS_KEY_NOT_FOUND,
        Context::LocalServer => {
            refuse_proxy(ctx, API, &class, context.0)?;
            WinError::INVALID_PARAMETER
        }
        Context::InProcess => {
            if let Some(reply) = take(ctx, API, &class, iid.get(), out.get(), None)? {
                return Ok(reply);
            }
            refuse_proxy(ctx, API, &class, context.0)?;
            WinError::SXS_KEY_NOT_FOUND
        }
    };
    if !registered_once(ctx, &class) {
        return Err(unsupported(API, Ole32Case::UnknownClass));
    }
    ctx.set_last_error(error)?;
    Ok(Reply::Return(REGDB_E_CLASSNOTREG))
}
