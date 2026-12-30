//! COM の初期化を終える関数 (`CoUninitialize`・`OleUninitialize`、combase の `RoUninitialize`)。測った決まりは [`super::calls`] と、
//! 終わりに手放すものの順の guest/dragdrop.golden・guest/comarshal.golden・guest/cocls.golden・guest/errgive.golden。

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::step::{Answer, Halt, KeepError, Operation, Step};

use super::{Apartment, Counts, OleRelease, ole_release, release_step};
use crate::classobj;
use crate::classobj::calls::{disconnect, refused, returned};
use crate::marshal::Home;
use crate::registry::{Done, Errand, Registry};
use crate::request::Request;

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// サーバを降ろした。
    Unloaded {
        /// 終わったアパートメントの種類。
        apartment: Apartment,
        /// プロセスの最後のアパートメントか。
        last: bool,
    },
    /// 最後のエラーを置いた。参照を後ろから手放す。
    Settled {
        /// 手放す参照。
        rest: Vec<u32>,
        /// プロセスの最後のアパートメントか。
        last: bool,
    },
    /// 手放す途中。
    Leaving(classobj::Next),
}

/// 一手。
type Flow = Step<Errand, Next>;

/// クラスのオブジェクトの一手 `flow` を、終わる関数の一手にする。
fn leaving(flow: classobj::calls::Flow) -> Flow {
    match flow {
        Step::Done(answer) => Step::Done(answer),
        Step::Ask(ask, next) => Step::Ask(Errand::Plain(ask), Next::Leaving(next)),
    }
}

/// 呼んだスレッドの COM の回数を一つ減らし、最後の一回ならアパートメントを終える。
fn leave(state: &mut Registry<'_>) -> Flow {
    let nothing = Step::Done(Answer::new(0));
    let Some(entered) = state.com.entered.get(&state.thread).copied() else { return nothing };
    if let Some(left) = release_step(entered) {
        state.com.entered.insert(state.thread, left);
        return nothing;
    }
    state.com.entered.remove(&state.thread);
    let last = state.com.entered.is_empty();
    Step::Ask(Errand::Unload { last, alone: last && state.wmi_idle }, Next::Unloaded { apartment: entered.apartment, last })
}

/// サーバを降ろした後: 最後のエラーを決め、手放す参照を集める。
fn unloaded(state: &mut Registry<'_>, apartment: Apartment, last: bool, automation: bool) -> Flow {
    if last {
        state.security.end();
    }
    let present = automation || state.drops.ended;
    state.drops.ended |= state.drops.marshaled;
    let error = state.com.uninitialized_error(present);
    let mut rest = state.drops.disconnect(state.thread);
    rest.extend(match apartment {
        Apartment::Single => state.marshals.end(Home::Single(state.thread)),
        Apartment::Multi if !state.com.has_multi() => state.marshals.end(Home::Multi),
        Apartment::Multi => Vec::new(),
    });
    rest.reverse();
    Step::Ask(Errand::Plain(Request::Error(KeepError(error.number()))), Next::Settled { rest, last })
}

/// 頼みが済んだ後の一手。
fn proceed(state: &mut Registry<'_>, next: Next, done: Done) -> Result<Flow, Halt> {
    match (next, done) {
        (Next::Unloaded { apartment, last }, Done::Unloaded { automation }) => Ok(unloaded(state, apartment, last, automation)),
        (Next::Settled { rest, last }, Done::Plain(_)) => disconnect(state, rest, last).map(leaving),
        (Next::Leaving(next), Done::Plain(told)) => returned(state, next, told).map(leaving),
        (Next::Unloaded { .. } | Next::Settled { .. } | Next::Leaving(_), _) => Err(Halt::Broken(Broken::State("アパートメントの終わりの続きに、別の頼みの済み方が届いた"))),
    }
}

/// 終わる関数を、始め方 `$start` で作る。
macro_rules! leaving_operation {
    ($(#[$doc:meta])* $name:ident, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = ();
            type State<'a> = Registry<'a>;
            type Ask = Errand;
            type Next = Next;

            fn start(mut state: Self::State<'_>, (): ()) -> Result<Flow, Halt> {
                $start(&mut state)
            }

            fn resume(mut state: Self::State<'_>, next: Next, done: Done) -> Result<Flow, Halt> {
                proceed(&mut state, next, done)
            }
        }
    };
}

fn uninitialize(state: &mut Registry<'_>) -> Result<Flow, Halt> {
    Ok(leave(state))
}

fn uninitialize_ole(state: &mut Registry<'_>) -> Result<Flow, Halt> {
    let ole = state.com.ole.get(&state.thread).copied().absent(Absent::NotFound, 0);
    match ole_release(Counts { ole, com: state.com.count(state.thread) }).map_err(refused)? {
        OleRelease::Nothing => Ok(Step::Done(Answer::new(0))),
        OleRelease::Release => {
            state.com.ole.insert(state.thread, ole.saturating_sub(1));
            Ok(leave(state))
        }
    }
}

leaving_operation!(
    /// `CoUninitialize()` と `RoUninitialize()`。
    CoUninitialize, uninitialize
);

leaving_operation!(
    /// `OleUninitialize()`。OLE の回数を一つ減らし、COM の回数を CoUninitialize と同じく減らす。どちらも初期化していないスレッドは
    /// 何もしない。
    OleUninitialize, uninitialize_ole
);
