//! 手続きを足し、尋ね、外す。

use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::portable::{CodeAt, LongPtr, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::{Chain, Key};
use super::{FALSE, Request, Subclassed, Subclasses, TRUE, Told, mismatched};
use crate::cases::Comctl32Case;

/// `SetWindowSubclass` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Setting {
    hwnd: Hwnd,
    proc: u32,
    id: u64,
    data: u64,
    owned: bool,
}

/// `SetWindowSubclass(ウィンドウ, 手続き, 番号, 値)`。NULL の手続き、無いウィンドウ、他のスレッドのウィンドウは FALSE。他は手続きを
/// 足して (同じ手続きと番号なら値を替えて) TRUE。最後のエラーは変えない。
pub struct SetWindowSubclass;

impl Operation for SetWindowSubclass {
    type Args = (Hwnd, CodeAt, LongPtr, LongPtr);
    type State<'a> = Subclasses<'a>;
    type Ask = Request;
    type Next = Setting;

    fn start(_: Subclasses<'_>, (hwnd, proc, id, data): Self::Args) -> Result<Step<Request, Setting>, Halt> {
        let proc = proc.at().get();
        if proc == 0 {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        Ok(Step::Ask(Request::Own(hwnd), Setting { hwnd, proc, id: id.0, data: data.0, owned: false }))
    }

    fn resume(state: Subclasses<'_>, next: Setting, reply: Told) -> Result<Step<Request, Setting>, Halt> {
        match reply {
            Told::Own(false) => Ok(Step::Done(Answer::new(FALSE))),
            Told::Own(true) if state.windows.contains_key(&next.hwnd) => set(state, next),
            Told::Own(true) => Ok(Step::Ask(Request::Replace(next.hwnd), Setting { owned: true, ..next })),
            Told::Old(old) if next.owned => {
                if let Some(old) = old {
                    state.windows.insert(next.hwnd, Subclassed { old, chain: Chain::default(), running: Vec::new() });
                }
                set(state, next)
            }
            Told::Old(_) | Told::Passed | Told::Returned(_) | Told::Written | Told::Restored(_) => Err(mismatched()),
        }
    }
}

fn set(state: Subclasses<'_>, Setting { hwnd, proc, id, data, owned: _ }: Setting) -> Result<Step<Request, Setting>, Halt> {
    let record = state.windows.get_mut(&hwnd).ok_or(Halt::Broken(sake_core::end::Broken::State("手続きを重ねた記録が無い")))?;
    record.chain.set(Key { proc, id }, data);
    Ok(Step::Done(Answer::new(TRUE)))
}

/// `GetWindowSubclass(ウィンドウ, 手続き, 番号, 値の受け取り先)`。重ねてあれば値を書いて TRUE、無ければ 0 を書いて FALSE。受け取り先が
/// NULL なら書かない。
///
/// # Errors
///
/// 受け取り先に書けなければ例外、32 ビットの呼び出しに収まらない値は扱わない使い方。
pub fn get_window_subclass(mut state: Subclasses<'_>, (hwnd, proc, id, out): (Hwnd, CodeAt, LongPtr, WordOut)) -> Result<Answer, Halt> {
    let found = state.windows.get(&hwnd).and_then(|record| record.chain.data(Key { proc: proc.at().get(), id: id.0 }));
    let (data, answer) = match found {
        Some(data) => (data, TRUE),
        None => (0, FALSE),
    };
    let Ok(bytes) = out.encoded_long(data) else { return Err(Halt::Refused(Comctl32Case::SubclassWideData.into())) };
    if out.at().get() != 0 {
        state.guest.write(out.at(), &bytes)?;
    }
    Ok(Answer::new(answer))
}

/// `RemoveWindowSubclass` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Removing {
    hwnd: Hwnd,
    removed: bool,
}

/// `RemoveWindowSubclass(ウィンドウ, 手続き, 番号)`。重ねてあれば外して TRUE、無ければ FALSE。最後のエラーは変えない。
pub struct RemoveWindowSubclass;

impl Operation for RemoveWindowSubclass {
    type Args = (Hwnd, CodeAt, LongPtr);
    type State<'a> = Subclasses<'a>;
    type Ask = Request;
    type Next = Removing;

    fn start(state: Subclasses<'_>, (hwnd, proc, id): Self::Args) -> Result<Step<Request, Removing>, Halt> {
        let removed = state.windows.get_mut(&hwnd).is_some_and(|record| record.chain.remove(Key { proc: proc.at().get(), id: id.0 }));
        match state.releasing(hwnd) {
            Some(release) => Ok(Step::Ask(release, Removing { hwnd, removed })),
            None => Ok(Step::Done(Answer::new(u32::from(removed)))),
        }
    }

    fn resume(state: Subclasses<'_>, Removing { hwnd, removed }: Removing, reply: Told) -> Result<Step<Request, Removing>, Halt> {
        let Told::Restored(restored) = reply else { return Err(mismatched()) };
        if restored {
            state.windows.remove(&hwnd);
        }
        Ok(Step::Done(Answer::new(u32::from(removed))))
    }
}
