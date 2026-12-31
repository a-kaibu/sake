//! acmDriverEnum: このプロセスだけの駆動部、Windows に入っている駆動部、全てのプロセスの駆動部の順に呼び返しを呼ぶ。決まりは
//! Windows 実機 (guest/dxsound.golden・guest/acmedge.golden・guest/acmuser.golden) で測った。

use sake_save::Save;
use sake_core::end::Broken;
use sake_winapi::args::Flags;
use sake_winapi::portable::{CodeAt, LongPtr};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answers::{INVALFLAG, INVALPARAM};
use crate::builtin::every;
use crate::driven::View;
use crate::host::Object;
use crate::script::Whom;
use crate::state::handles::Handles;
use crate::visit::{Visit, finished, notify, refresh};

#[cfg(test)]
mod tests;

/// acmDriverEnum の旗: ACM_DRIVERENUMF_NOLOCAL と ACM_DRIVERENUMF_DISABLED。
const ENUM_NO_LOCAL: u32 = 0x4000_0000;
const ENUM_DISABLED: u32 = 0x8000_0000;

/// 呼び手の呼び返しと、その値と、旗。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asked {
    /// 呼び返し。
    target: u32,
    /// 呼び手の dwInstance。
    instance: u64,
    /// 呼び手の旗。
    flags: u32,
}

/// 列挙の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 駆動部の一覧を初めて使うので、最後のエラーを 0 にした後。
    Loaded(Asked),
    /// 並びが変わったことを知らせている。
    Notifying {
        /// 呼び手の引数。
        asked: Asked,
        /// まだ知らせていない駆動部。
        rest: Vec<Whom>,
    },
    /// 呼び返しを呼んでいる。
    Listing {
        /// 呼び手の引数。
        asked: Asked,
        /// 残りの駆動部の HACMDRIVERID と fdwSupport。
        rest: Vec<(u32, u32)>,
    },
}

/// acmDriverEnum。使えなくした駆動部は無いので、ACM_DRIVERENUMF_DISABLED は並びを変えない。
///
/// # 契約
/// - 後: 呼び返しが NULL なら MMSYSERR_INVALPARAM、知らない旗は MMSYSERR_INVALFLAG (どちらも最後のエラーは変えない)。他は、初めて一覧を使うなら最後のエラーを 0 にし、全てのプロセスの駆動部が二つあれば並びを入れ替えて知らせた後、このプロセスだけの駆動部 (ACM_DRIVERENUMF_NOLOCAL なら除く)、Windows に入っている駆動部、全てのプロセスの駆動部の順に呼び返しを呼ぶ。呼び返しが 0 を返すか駆動部が尽きれば、最後のエラーを 0 にして MMSYSERR_NOERROR @test(prop_the_enumeration_calls_every_listed_driver_once) @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
pub enum Enum {}

impl Operation for Enum {
    type Args = (CodeAt, LongPtr, Flags);
    type State<'a> = View<'a>;
    type Ask = Visit;
    type Next = Next;

    fn start(view: View<'_>, (target, instance, flags): Self::Args) -> Result<Step<Visit, Next>, Halt> {
        if target.at().get() == 0 {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        if flags.0 & !(ENUM_NO_LOCAL | ENUM_DISABLED) != 0 {
            return Ok(Step::Done(Answer::new(INVALFLAG)));
        }
        let asked = Asked { target: target.at().get(), instance: instance.0, flags: flags.0 };
        let handles = view.handles;
        if !std::mem::replace(&mut handles.loaded, true) {
            return Ok(Step::Ask(Visit::Quiet, Next::Loaded(asked)));
        }
        loaded(handles, asked)
    }

    fn resume(view: View<'_>, next: Next, reply: u32) -> Result<Step<Visit, Next>, Halt> {
        match next {
            Next::Loaded(asked) => loaded(view.handles, asked),
            Next::Notifying { asked, rest } => notifying(view.handles, asked, rest),
            Next::Listing { asked, rest } => visit(asked, if reply == 0 { Vec::new() } else { rest }),
        }
    }
}

/// 一覧を使えるようにした後。
fn loaded(handles: &mut Handles, asked: Asked) -> Result<Step<Visit, Next>, Halt> {
    match refresh(handles) {
        Some(everyone) => Ok(Step::Ask(Visit::Quiet, Next::Notifying { asked, rest: everyone })),
        None => listed(handles, asked),
    }
}

/// 残りの駆動部 `rest` へ知らせ、知らせ終えたら列挙する。
fn notifying(handles: &Handles, asked: Asked, mut rest: Vec<Whom>) -> Result<Step<Visit, Next>, Halt> {
    if rest.is_empty() {
        return listed(handles, asked);
    }
    let whom = rest.remove(0);
    Ok(Step::Ask(notify(whom), Next::Notifying { asked, rest }))
}

/// 今の並びの全ての駆動部で、呼び返しを呼び始める。
fn listed(handles: &Handles, asked: Asked) -> Result<Step<Visit, Next>, Halt> {
    let mut rest = if asked.flags & ENUM_NO_LOCAL == 0 { handles.own_ids(false) } else { Vec::new() };
    for (place, driver) in every() {
        rest.push((Object::Driver.handle(place.0).ok_or(Halt::Broken(Broken::State("駆動部の番号")))?, driver.support()));
    }
    rest.extend(handles.own_ids(true));
    visit(asked, rest)
}

/// 残りの駆動部 `rest` の初めで呼び返しを呼ぶ。もう無ければ列挙を終える。
fn visit(asked: Asked, mut rest: Vec<(u32, u32)>) -> Result<Step<Visit, Next>, Halt> {
    if rest.is_empty() {
        return Ok(Step::Done(finished()));
    }
    let (id, support) = rest.remove(0);
    let call = Visit::Call { procedure: asked.target, args: vec![u64::from(id), asked.instance, u64::from(support)] };
    Ok(Step::Ask(call, Next::Listing { asked, rest }))
}
