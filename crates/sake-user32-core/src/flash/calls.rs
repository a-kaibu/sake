//! FlashWindow と FlashWindowEx の処理。

#[cfg(test)]
mod tests;

use kome::{Instant, ThreadId};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Flags, Hwnd, Lparam, Lresult, MessageNumber, Wparam};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault as _};
use sake_winapi::portable::FlashInfoIn;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, Word};

use super::{Asked, Call, Info, NARROW_INFO, Seen, State, WIDE_INFO, asked, due_after, info, plain, start, stop, tick};
use crate::send::{Send, Windows};

/// WM_NCACTIVATE。
const WM_NCACTIVATE: MessageNumber = MessageNumber(0x0086);

/// 0 でない戻り値 (Windows 実機の値)。
const LIT: u32 = 0x8000;

/// dwTimeout が 0 のときの点滅の間隔 (ミリ秒)。カーソルの点滅の間隔 (guest/flashmore.golden の interval)。
const DEFAULT_INTERVAL: u32 = 530;

/// 次の一打ちの時刻と、一打ちの間隔 (ミリ秒)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Beat {
    /// 時刻。
    #[save(1)]
    due: Instant,
    /// 間隔。
    #[save(2)]
    interval: u32,
}

impl Beat {
    /// `now` から一つ後の一打ち。
    fn after(now: Instant, interval: u32) -> Self {
        Self { due: Instant::from_nanos(due_after(now.nanos(), interval)), interval }
    }
}

/// 始めでないか点滅しているウィンドウの、状態と次の一打ち。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Flashes(BTreeMap<Hwnd, (State, Beat)>);

impl Flashes {
    /// ウィンドウ `hwnd` の状態。覚えていなければ始め。
    #[must_use]
    pub fn state(&self, hwnd: Hwnd) -> State {
        self.0.get(&hwnd).map(|(state, _)| *state).absent(Absent::NotFound, State::default())
    }

    /// 状態を置く。始めで点滅の無いウィンドウは忘れる。
    fn set(&mut self, hwnd: Hwnd, state: State, beat: Beat) {
        if state == State::default() {
            self.0.remove(&hwnd);
        } else {
            self.0.insert(hwnd, (state, beat));
        }
    }

    /// 壊したウィンドウ `hwnd` を忘れる。
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }

    /// スレッド `thread` のウィンドウの点滅の、最も近い一打ちの時刻とウィンドウ。
    #[must_use]
    pub fn next(&self, thread: ThreadId, windows: &dyn Windows) -> Option<(Instant, Hwnd)> {
        let mut nearest: Option<(Instant, Hwnd)> = None;
        for (hwnd, (state, beat)) in &self.0 {
            let runs = state.run.is_some() && windows.thread_of(*hwnd) == Some(thread);
            if runs && nearest.is_none_or(|(due, _)| beat.due < due) {
                nearest = Some((beat.due, *hwnd));
            }
        }
        nearest
    }

    /// 時刻の来た点滅を一つ打つ。`seen` はウィンドウの様子。描くウィンドウと枠を返し、時刻の来た点滅が無ければ `None`。
    pub fn beat(&mut self, thread: ThreadId, windows: &dyn Windows, now: Instant, seen: impl FnOnce(Hwnd) -> Seen) -> Option<(Hwnd, Option<bool>)> {
        let (_, hwnd) = self.next(thread, windows).filter(|(due, _)| *due <= now)?;
        let (state, beat) = *self.0.get(&hwnd)?;
        let step = tick(state, seen(hwnd));
        self.set(hwnd, step.next, Beat::after(now, beat.interval));
        Some((hwnd, step.draws))
    }
}

/// 点滅の関数の借りる状態。
pub struct Flasher<'a> {
    /// 点滅。
    pub flashes: &'a mut Flashes,
    /// ウィンドウ。
    pub windows: &'a dyn Windows,
    /// 活性の枠を持つウィンドウ。
    pub active: Option<Hwnd>,
    /// 今の時刻。
    pub now: Instant,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 点滅の関数の一手。続きは決まった答え。
type Flashed = Result<Step<Send, Answer>, Halt>;

impl Flasher<'_> {
    /// 一つの出来事の結果を置き、描く枠があれば WM_NCACTIVATE を送ってから答える。
    fn settle(self, hwnd: Hwnd, step: super::Step, beat: Beat) -> Flashed {
        self.flashes.set(hwnd, step.next, beat);
        let answer = Answer::new(if step.returns { LIT } else { FALSE });
        Ok(match step.draws {
            Some(lit) => Step::Ask(Send { hwnd, message: WM_NCACTIVATE, wparam: Wparam(u32::from(lit)), lparam: Lparam(0) }, answer),
            None => Step::Done(answer),
        })
    }

    /// 番地 `at` の FLASHWINFO。[`info`] の拒むものは `None`。
    fn asked_for(&mut self, at: FlashInfoIn) -> Result<Option<Info>, Halt> {
        Ok(match at.width() {
            Word::Narrow => info(&self.guest.read::<NARROW_INFO>(at.at())?),
            Word::Wide => info(&self.guest.read::<WIDE_INFO>(at.at())?),
        })
    }
}

/// 断る答え。
const fn refused(error: WinError) -> Flashed {
    Ok(Step::Done(Answer::fail(error, FALSE)))
}

/// `FlashWindow(hwnd, invert)`。
pub struct FlashWindow;

impl Operation for FlashWindow {
    type Args = (Hwnd, Flags);
    type State<'a> = Flasher<'a>;
    type Ask = Send;
    type Next = Answer;

    /// # 契約
    /// - 後: NULL と無いウィンドウは ERROR_INVALID_PARAMETER で 0。[`plain`] の通りに状態を進め、描く枠があれば WM_NCACTIVATE を送って戻り値を返す @test(sake::guests flashw::the_default_host_matches_windows) @test(sake::guests flashoff::the_default_host_matches_windows)
    fn start(state: Flasher<'_>, (hwnd, invert): (Hwnd, Flags)) -> Flashed {
        if state.windows.thread_of(hwnd).is_none() {
            return refused(WinError::INVALID_PARAMETER);
        }
        let (was, beat) = state.flashes.0.get(&hwnd).copied().absent(Absent::NotFound, (State::default(), Beat { due: state.now, interval: DEFAULT_INTERVAL }));
        let step = plain(was, Call { invert: invert.0 != 0, active: state.active == Some(hwnd) });
        state.settle(hwnd, step, beat)
    }

    fn resume(_: Flasher<'_>, next: Answer, _: Lresult) -> Flashed {
        Ok(Step::Done(next))
    }
}

/// `FlashWindowEx(info)`。
pub struct FlashWindowEx;

impl Operation for FlashWindowEx {
    type Args = (FlashInfoIn,);
    type State<'a> = Flasher<'a>;
    type Ask = Send;
    type Next = Answer;

    /// # 契約
    /// - 後: 読めない番地は ERROR_NOACCESS、大きさか旗か窓が違えば ERROR_INVALID_PARAMETER で 0。止める旗は [`stop`]、他は [`start`] の通りに状態を進めて点滅を始める @test(sake::guests flashex::the_default_host_matches_windows) @test(sake::guests flashex2::the_default_host_matches_windows)
    fn start(mut state: Flasher<'_>, (at,): (FlashInfoIn,)) -> Flashed {
        let info = match state.asked_for(at).or_fault()? {
            Ok(Some(info)) => info,
            Ok(None) => return refused(WinError::INVALID_PARAMETER),
            Err(fault) => return refused(WinError::of_buffer(fault, Side::Out)),
        };
        let hwnd = Hwnd(info.window);
        let (Some(wanted), Some(_)) = (asked(info.flags), state.windows.thread_of(hwnd)) else { return refused(WinError::INVALID_PARAMETER) };
        let (was, active) = (state.flashes.state(hwnd), state.active == Some(hwnd));
        let step = match wanted {
            Asked::Stop => stop(was, active),
            Asked::Flash(wants) => start(was, wants, info.count, active),
        };
        let beat = Beat::after(state.now, if info.timeout == 0 { DEFAULT_INTERVAL } else { info.timeout });
        state.settle(hwnd, step, beat)
    }

    fn resume(_: Flasher<'_>, next: Answer, _: Lresult) -> Flashed {
        Ok(Step::Done(next))
    }
}
