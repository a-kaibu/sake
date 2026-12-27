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
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_user32_core::send::Windows;
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::Wtsapi32Case;

const FALSE: u32 = 0;
const TRUE: u32 = 1;

/// 通知を受けるセッションの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
    /// - 後: 0 は自分のセッション、1 は全てのセッション @kani(wts_registrations) @test(registering_and_leaving_count)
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Scopes {
    /// 一つの範囲だけ。
    One(Scope),
    /// 両方の範囲。
    Both,
    /// 両方を登録してから外したもの。どちらの範囲が残るかは測った出力に表れない。
    Either,
}

/// 一つのウィンドウの登録 (一つ以上)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
/// - 後: 数を一つ増やし、範囲を足す。その範囲が無かったときだけ `fresh` @kani(wts_registrations) @test(registering_and_leaving_count)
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
/// - 後: 数を一つ減らす。両方の範囲があったなら、残るのはどちらかになる @kani(wts_registrations) @test(registering_and_leaving_count)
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

/// セッションの通知を受けるウィンドウの登録。登録の無いウィンドウは入れない。ハンドルは使い回さないので、壊した
/// ウィンドウの登録が別のウィンドウのものになることはない。
#[derive(Debug, Default, Save)]
pub struct Registrations(BTreeMap<Hwnd, Registration>);

/// 登録と取り消しの関数が借りる状態。
pub struct Notifying<'a> {
    /// 登録。
    pub registrations: &'a mut Registrations,
    /// ウィンドウの一覧。
    pub windows: &'a dyn Windows,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

impl Notifying<'_> {
    /// ウィンドウ `hwnd` が生きていて、呼び出したスレッドのものか。
    ///
    /// # 契約
    /// - 拒む: 他のスレッドのウィンドウ (Windows で測っていない) は `Refused`
    /// - 後: 自分のスレッドのウィンドウなら true、NULL か壊したウィンドウなら false @test(registering_and_leaving_count) @test(sake::guests wtsnotif::the_default_host_matches_windows)
    fn own_window(&self, hwnd: Hwnd) -> Result<bool, Halt> {
        match self.windows.thread_of(hwnd) {
            None => Ok(false),
            Some(owner) if owner == self.thread => Ok(true),
            Some(_) => Err(Halt::Refused(Wtsapi32Case::OtherThreadsWindow.into())),
        }
    }
}

/// `WTSRegisterSessionNotification(ウィンドウ, 種類)`。
///
/// # Errors
///
/// 他のスレッドのウィンドウと、数え切れない登録。
///
/// # 契約
/// - 後: ウィンドウの登録を一つ増やして TRUE。その範囲が初めてなら最後のエラーを 0 にし、既に在れば変えない。NULL か壊したウィンドウ、2 以上の種類は FALSE と ERROR_INVALID_PARAMETER @test(registering_and_leaving_count) @test(sake::guests wtsnotif::the_default_host_matches_windows)
pub fn register(state: Notifying<'_>, (hwnd, flags): (Hwnd, Flags)) -> Result<Answer, Halt> {
    let Some(scope) = Scope::of(flags.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    if !state.own_window(hwnd)? {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let held = state.registrations.0.get(&hwnd).copied();
    let entered = match entered(held, scope) {
        Ok(entered) => entered,
        Err(case) => return Err(Halt::Refused(case.into())),
    };
    state.registrations.0.insert(hwnd, entered.now);
    Ok(if entered.fresh { Answer::fail(WinError::SUCCESS, TRUE) } else { Answer::new(TRUE) })
}

/// `WTSUnRegisterSessionNotification(ウィンドウ)`。
///
/// # Errors
///
/// 他のスレッドのウィンドウ。
///
/// # 契約
/// - 後: ウィンドウの登録を一つ減らして TRUE (最後のエラーは変えない)。登録が無ければ FALSE と ERROR_FILE_NOT_FOUND、NULL か壊したウィンドウは FALSE と ERROR_INVALID_PARAMETER @test(registering_and_leaving_count) @test(sake::guests wtsnotif::the_default_host_matches_windows)
pub fn unregister(state: Notifying<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if !state.own_window(hwnd)? {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let Some(held) = state.registrations.0.get(&hwnd).copied() else { return Ok(Answer::fail(WinError::FILE_NOT_FOUND, FALSE)) };
    match left(held) {
        Some(now) => state.registrations.0.insert(hwnd, now),
        None => state.registrations.0.remove(&hwnd),
    };
    Ok(Answer::new(TRUE))
}
