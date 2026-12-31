//! 登録したクラスのオブジェクト (`CoRegisterClassObject`・`CoRevokeClassObject`・`CoGetClassObject`)。
//!
//! 全て Windows 実機 (guest/cocls.golden) で測った。
//! - 初期化していないスレッドは CO_E_NOTINITIALIZED。CoSuspendClassObjects と CoResumeClassObjects はいつでも S_OK で、進程内の
//!   要求は止まらない。
//! - 登録は AddRef を一回呼ぶ。取り消しは IMarshal と IUnknown を QueryInterface し、二回 Release する。知らないクッキーは S_OK。
//! - 取り出しは AddRef、求める IID の QueryInterface、Release の順で呼び、最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
//!   CoCreateInstance ([`crate::activate`]) は IClassFactory を取り出し、CreateInstance を呼んでから、取り出したものを Release する。
//! - ほかのプロセスへの取り出しは COM の代理を通る (測っていない)。登録と別のスレッドからの呼び出しも測っていない。

use sake_winapi::portable::WordOut;
use sake_winapi::args::{Flags, Number, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Slot;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{After, Instance, Next, Revocation, Wanted};
use crate::activate::class::Context;
use crate::cases::Ole32Case;
use crate::classes::{Check, Clsid, Terms, check};
use crate::guid::calls::{E_INVALIDARG, S_OK, read_guid};
use crate::out::give_pointer;
use crate::registry::Registry;
use crate::request::{Request, Told};

mod steps;
#[cfg(test)]
mod tests;

pub(crate) use steps::{disconnect, returned, revoke};

/// CO_E_NOTINITIALIZED。
pub(crate) const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
/// REGDB_E_CLASSNOTREG。
pub(crate) const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;

/// 一手。
pub(crate) type Flow = Step<Request, Next>;

/// 扱わない使い方で止まる。
pub(crate) fn refused(case: Ole32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 出力先 `out` へ `value` を書く。NULL と書けない出力先は扱わない。
pub(crate) fn give(guest: &mut Guest<'_>, out: Va, value: u32) -> Result<(), Halt> {
    if out.get() == 0 {
        return Err(refused(Ole32Case::NullOrUnwritableOut));
    }
    refuse_fault(guest.write(out, &value.to_le_bytes()), Ole32Case::NullOrUnwritableOut)
}

/// クラス `class` の登録を進程内の要求として取り出し、`wanted` へ使い始める。見える登録が無ければ `None`。一度きりの登録は使い切る。
///
/// # Errors
///
/// 登録と別のスレッドは扱わない。
pub(crate) fn take(state: &mut Registry<'_>, class: &Clsid, wanted: Wanted) -> Result<Option<Flow>, Halt> {
    if !state.classes.open_to(state.thread) {
        return Err(refused(Ole32Case::ClassOtherThread));
    }
    let Some(object) = state.classes.table.take(class) else { return Ok(None) };
    Ok(Some(Step::Ask(state.method(object, Slot::ADD_REF, Vec::new())?, Next::Held { object, wanted })))
}

/// 文脈 `context` の要求が、ほかのプロセスへの登録から代理を通るなら扱わない。
///
/// # Errors
///
/// 上の要求。
pub(crate) fn refuse_proxy(state: &Registry<'_>, class: &Clsid, context: ValueType) -> Result<(), Halt> {
    if state.classes.through_proxy(class, context.0) { Err(refused(Ole32Case::ClassProxy)) } else { Ok(()) }
}

/// `CoSuspendClassObjects()` と `CoResumeClassObjects()`。止まるのはほかのプロセスからの要求だけで、sake にほかのプロセスへの登録の
/// 取り出しは無いので、どちらも S_OK を返すだけ。
///
/// # Errors
///
/// 無い。
pub const fn class_objects_gate((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(S_OK))
}

/// CoRegisterClassObject の引数。
type Registering = (Va, Va, ValueType, Flags, Va);

fn register(state: &mut Registry<'_>, (clsid, object, context, flags, cookie): Registering) -> Result<Flow, Halt> {
    let answer = |answer| Ok(Step::Done(Answer::new(answer)));
    let missing = object.get() == 0 || cookie.get() == 0;
    if !state.com.initialized(state.thread) {
        return if missing { Err(refused(Ole32Case::ClassArguments)) } else { answer(CO_E_NOTINITIALIZED) };
    }
    if cookie.get() == 0 {
        return answer(E_INVALIDARG);
    }
    give(&mut state.guest, cookie, 0)?;
    if missing {
        return answer(E_INVALIDARG);
    }
    let terms = Terms { context: context.0, flags: flags.0 };
    match check(terms) {
        Check::Refuse => answer(E_INVALIDARG),
        Check::Unmeasured => Err(refused(Ole32Case::ClassArguments)),
        Check::Agile => steps::agile(state, object.get()),
        Check::Accept => {
            let class = read_guid(&mut state.guest, clsid)?;
            if !state.classes.open_to(state.thread) {
                return Err(refused(Ole32Case::ClassOtherThread));
            }
            state.classes.owner = Some(state.thread);
            let issued = state.classes.table.register(class, object.get(), terms).ok_or(refused(Ole32Case::InitCountExhausted))?;
            give(&mut state.guest, cookie, issued)?;
            Ok(Step::Ask(state.method(object.get(), Slot::ADD_REF, Vec::new())?, Next::Registered))
        }
    }
}

fn unregister(state: &mut Registry<'_>, (cookie,): (Number,)) -> Result<Flow, Halt> {
    if !state.com.initialized(state.thread) {
        return Ok(Step::Done(Answer::new(CO_E_NOTINITIALIZED)));
    }
    if !state.classes.open_to(state.thread) {
        return Err(refused(Ole32Case::ClassOtherThread));
    }
    match state.classes.table.revoke(cookie.0) {
        Some(object) => revoke(state, Box::new(Revocation { object, later: Vec::new(), after: After::Answer })),
        None => Ok(Step::Done(Answer::new(S_OK))),
    }
}

fn obtain(state: &mut Registry<'_>, (clsid, context, server, iid, out): (Va, ValueType, Va, Va, WordOut)) -> Result<Flow, Halt> {
    let initialized = state.com.initialized(state.thread);
    let first = state.com.first_activation();
    if server.get() != 0 || out.at().get() == 0 {
        return Err(refused(Ole32Case::ClassArguments));
    }
    give_pointer(&mut state.guest, out, 0)?;
    if !initialized {
        return Ok(Step::Done(if first { Answer::fail(WinError::SUCCESS, CO_E_NOTINITIALIZED) } else { Answer::new(CO_E_NOTINITIALIZED) }));
    }
    let class = read_guid(&mut state.guest, clsid)?;
    let error = match Context::of(context.0).ok_or(refused(Ole32Case::ClassArguments))? {
        Context::NoServer => WinError::SXS_KEY_NOT_FOUND,
        Context::LocalServer => {
            refuse_proxy(state, &class, context)?;
            WinError::INVALID_PARAMETER
        }
        Context::InProcess => {
            if let Some(flow) = take(state, &class, Wanted::Object(Instance { iid, out }))? {
                return Ok(flow);
            }
            refuse_proxy(state, &class, context)?;
            WinError::SXS_KEY_NOT_FOUND
        }
    };
    if !state.classes.table.knows(&class) {
        return Err(refused(Ole32Case::UnknownClass));
    }
    Ok(Step::Done(Answer::fail(error, REGDB_E_CLASSNOTREG)))
}

/// クラスのオブジェクトの関数を、引数 `$args` と始め方 `$start` で作る。
macro_rules! class_operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Registry<'a>;
            type Ask = Request;
            type Next = Next;

            fn start(mut state: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
                $start(&mut state, args)
            }

            fn resume(mut state: Self::State<'_>, next: Next, told: Told) -> Result<Flow, Halt> {
                returned(&mut state, next, told)
            }
        }
    };
}

class_operation!(
    /// `CoRegisterClassObject(クラス, オブジェクト, 文脈, 旗, クッキー)`。
    CoRegisterClassObject, Registering, register
);

class_operation!(
    /// `CoRevokeClassObject(クッキー)`。
    CoRevokeClassObject, (Number,), unregister
);

class_operation!(
    /// `CoGetClassObject(クラス, 文脈, サーバ, IID, 出力先)`。
    CoGetClassObject, (Va, ValueType, Va, Va, WordOut), obtain
);
