//! セッションの通知の登録 (`WTSRegisterSessionNotification`・`WTSUnRegisterSessionNotification`)。
//!
//! 全て Windows 実機 (guest/wtsnotif.golden) で測った:
//! - 登録はウィンドウごとに数える。同じ種類を二度登録すれば二つ、外すと一つ減り、無くなれば外す呼び出しは FALSE と
//!   ERROR_FILE_NOT_FOUND。
//! - 登録はその種類が初めてなら最後のエラーを 0 にし、既に在れば変えない。外すときは変えない。
//! - NULL か壊したウィンドウと、2 以上の種類は FALSE と ERROR_INVALID_PARAMETER。
//! - 登録も取り消しもメッセージを送らない。WM_WTSSESSION_CHANGE はセッションの切り替えや施錠で送られるもので、
//!   sake のセッションはつながったまま変わらない。

#[cfg(kani)]
mod proofs;

use crate::win::args::{Flags};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Wtsapi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::Hwnd;
use crate::win::wtsapi32::Wtsapi32;

/// セッションの通知の登録の関数。
pub static APIS: [Api; 2] = [
    api!(Wtsapi32, "WTSRegisterSessionNotification", typed wts_register_session_notification),
    api!(Wtsapi32, "WTSUnRegisterSessionNotification", typed wts_un_register_session_notification),
];

/// 通知を受けるセッションの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// 自分のセッション (NOTIFY_FOR_THIS_SESSION)。
    This,
    /// 全てのセッション (NOTIFY_FOR_ALL_SESSIONS)。
    All,
}

impl Scope {
    /// WTSRegisterSessionNotification の種類の引数。
    ///
    /// # 契約
    /// - 拒む: 0 と 1 の他は `None` (guest/wtsnotif.golden の register.flags2)
    /// - 後: 0 は自分のセッション、1 は全てのセッション @kani(wts_registrations) @test(sake::guests wtsnotif::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Scope>)]
    #[must_use]
    pub const fn of(flags: u32) -> Option<Scope> {
        match flags {
            0 => Some(Scope::This),
            1 => Some(Scope::All),
            _ => None,
        }
    }
}

/// 登録してある範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scopes {
    /// 一つの範囲だけ。
    One(Scope),
    /// 両方の範囲。
    Both,
    /// 両方を登録してから外したもの。どちらの範囲が残るかは測った出力に表れない。
    Either,
}

/// 一つのウィンドウの登録 (一つ以上)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration {
    /// 登録してある範囲。
    pub scopes: Scopes,
    /// 登録の数 (外すと一つ減る)。
    pub count: u32,
}

/// 登録したときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entered {
    /// 登録した後のウィンドウの登録。
    pub now: Registration,
    /// その範囲が初めてで、最後のエラーを 0 にするか。
    pub fresh: bool,
}

/// 登録 `held` のウィンドウに範囲 `scope` を登録する。
///
/// # 契約
/// - 拒む: 両方の範囲を登録してから外したウィンドウなら `RegisteredAfterMixedRemoval`、数が 32 ビットを超えれば `RegistrationsRunOut`
/// - 後: 数を一つ増やし、範囲を足す。その範囲が無かったときだけ `fresh` @kani(wts_registrations) @test(sake::guests wtsnotif::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (超えれば拒む)
#[flux_rs::spec(fn(Option<Registration>, Scope) -> Result<Entered, Wtsapi32Case>)]
pub const fn entered(held: Option<Registration>, scope: Scope) -> Result<Entered, Wtsapi32Case> {
    let Some(held) = held else {
        return Ok(Entered { now: Registration { scopes: Scopes::One(scope), count: 1 }, fresh: true });
    };
    let (scopes, fresh) = match (held.scopes, scope) {
        (Scopes::One(Scope::This), Scope::This) | (Scopes::One(Scope::All), Scope::All) | (Scopes::Both, Scope::This | Scope::All) => (held.scopes, false),
        (Scopes::One(Scope::This), Scope::All) | (Scopes::One(Scope::All), Scope::This) => (Scopes::Both, true),
        (Scopes::Either, Scope::This | Scope::All) => return Err(Wtsapi32Case::RegisteredAfterMixedRemoval),
    };
    match held.count.checked_add(1) {
        Some(count) => Ok(Entered { now: Registration { scopes, count }, fresh }),
        None => Err(Wtsapi32Case::RegistrationsRunOut),
    }
}

/// 登録 `held` を一つ外した後の登録。
///
/// # 契約
/// - 拒む: 最後の一つなら `None` (登録が無くなる)
/// - 後: 数を一つ減らす。両方の範囲があったなら、残るのはどちらかになる @kani(wts_registrations) @test(sake::guests wtsnotif::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (1 以下なら無くなる)
#[flux_rs::spec(fn(Registration) -> Option<Registration>)]
#[must_use]
pub const fn left(held: Registration) -> Option<Registration> {
    match held.count.checked_sub(1) {
        None | Some(0) => None,
        Some(count) => {
            let scopes = match held.scopes {
                Scopes::One(scope) => Scopes::One(scope),
                Scopes::Both | Scopes::Either => Scopes::Either,
            };
            Some(Registration { scopes, count })
        }
    }
}

/// ウィンドウ `hwnd` が生きていて、呼び出したスレッドのものか。
///
/// # 契約
/// - 拒む: 他のスレッドのウィンドウ (Windows で測っていない) なら `End`
/// - 後: 自分のスレッドのウィンドウなら true、NULL か壊したウィンドウなら false @test(sake::guests wtsnotif::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Wtsapi32>, &str, Hwnd) -> Result<bool, End>)]
fn own_window(ctx: &Ctx<'_, '_, Wtsapi32>, api: &'static str, hwnd: Hwnd) -> Result<bool, End> {
    match super::needs::window_thread(ctx, hwnd) {
        None => Ok(false),
        Some(owner) if owner == ctx.thread() => Ok(true),
        Some(_) => Err(unsupported(api, Wtsapi32Case::OtherThreadsWindow)),
    }
}

/// `WTSRegisterSessionNotification(ウィンドウ, 種類)`。
///
/// # 契約
/// - 拒む: [`own_window`] と [`entered`] の拒むものなら `End`
/// - 後: ウィンドウの登録を一つ増やして TRUE。その範囲が初めてなら最後のエラーを 0 にし、既に在れば変えない。NULL か壊したウィンドウ、2 以上の種類は FALSE と ERROR_INVALID_PARAMETER @test(sake::guests wtsnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Hwnd, Flags)) -> Result<Reply, End>)]
fn wts_register_session_notification(ctx: &mut Ctx<'_, '_, Wtsapi32>, (hwnd, flags): (Hwnd, Flags)) -> Result<Reply, End> {
    const API: &str = "WTSRegisterSessionNotification";
    let Some(scope) = Scope::of(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if !own_window(ctx, API, hwnd)? {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let held = ctx.dll().registered.get(&hwnd).copied();
    let entered = entered(held, scope).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().registered.insert(hwnd, entered.now);
    if entered.fresh {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `WTSUnRegisterSessionNotification(ウィンドウ)`。
///
/// # 契約
/// - 拒む: [`own_window`] の拒むものなら `End`
/// - 後: ウィンドウの登録を一つ減らして TRUE (最後のエラーは変えない)。登録が無ければ FALSE と ERROR_FILE_NOT_FOUND、NULL か壊したウィンドウは FALSE と ERROR_INVALID_PARAMETER @test(sake::guests wtsnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Wtsapi32>, (Hwnd,)) -> Result<Reply, End>)]
fn wts_un_register_session_notification(ctx: &mut Ctx<'_, '_, Wtsapi32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    const API: &str = "WTSUnRegisterSessionNotification";
    if !own_window(ctx, API, hwnd)? {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(held) = ctx.dll().registered.get(&hwnd).copied() else { return ctx.fail(WinError::FILE_NOT_FOUND, FALSE) };
    match left(held) {
        Some(now) => ctx.dll_mut().registered.insert(hwnd, now),
        None => ctx.dll_mut().registered.remove(&hwnd),
    };
    Ok(Reply::Return(TRUE))
}
