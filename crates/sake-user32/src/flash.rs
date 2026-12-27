//! FlashWindow と FlashWindowEx。決まりは [`sake_user32_core::flash`] (Windows 実機 guest/flashw.golden・flashex.golden・
//! flashex2.golden・flashmore.golden)。点滅の一打ちはウィンドウのスレッドがメッセージを取り出すときに打つ。

use kome::{Instant, ThreadId};
use sake::end::End;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE};
use sake::win::args::{Flags, Hwnd};
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::portable::FlashInfoIn;
use sake::win::word::Word;
use sake_cpu::exec::MemFault;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::flash::{Asked, Call, Info, NARROW_INFO, Seen, State, Step, WIDE_INFO, asked, due_after, flash, info, interrupt, start, stop, tick};

use crate::User;
use crate::api::send;
use crate::input::WM_NCACTIVATE;

/// 点滅の関数。
pub static APIS: [Api; 2] = [row!(User32, "FlashWindow", portable flash_window), row!(User32, "FlashWindowEx", portable flash_window_ex)];

/// FlashWindow の 0 でない戻り値 (Windows 実機の値)。
const LIT: u32 = 0x8000;

/// dwTimeout が 0 のときの点滅の間隔 (ミリ秒)。カーソルの点滅の間隔 (guest/flashmore.golden の interval)。
const DEFAULT_INTERVAL: u32 = 530;

/// ウィンドウの点滅の状態と、次の一打ちの時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Flashing {
    /// 並びと点滅。
    #[save(1)]
    state: State,
    /// 次の一打ちの時刻。
    #[save(2)]
    due: Instant,
    /// 一打ちの間隔 (ミリ秒)。
    #[save(3)]
    interval: u32,
}

/// `now` から `interval` ミリ秒後。
fn later(now: Instant, interval: u32) -> Instant {
    Instant::from_nanos(due_after(now.nanos(), interval))
}

impl User {
    /// ウィンドウ `hwnd` が活性の枠を持つか。
    fn shows_active(&self, hwnd: Hwnd) -> bool {
        let activation = &self.desktop.activation;
        activation.active() == Some(hwnd) && activation.focused() && !activation.behind()
    }

    /// ウィンドウ `hwnd` の点滅の状態。
    fn flashing(&self, hwnd: Hwnd) -> State {
        self.flashes.get(&hwnd).map(|flashing| flashing.state).absent(Absent::NotFound, State::default())
    }

    /// 状態を置く。始めで点滅の無いウィンドウは忘れる。
    fn set_flashing(&mut self, hwnd: Hwnd, state: State, (due, interval): (Instant, u32)) {
        if state == State::default() {
            self.flashes.remove(&hwnd);
        } else {
            self.flashes.insert(hwnd, Flashing { state, due, interval });
        }
    }

    /// スレッド `thread` のウィンドウの点滅の、最も近い一打ちの時刻。
    ///
    /// # 契約
    /// - 拒む: 点滅するウィンドウが無ければ `None`
    /// - 後: 最も近い時刻 @test(sake::guests flashmore::the_default_host_matches_windows)
    pub(crate) fn next_flash(&self, thread: ThreadId) -> Option<(Instant, Hwnd)> {
        let mut nearest: Option<(Instant, Hwnd)> = None;
        for (&hwnd, flashing) in &self.flashes {
            if flashing.state.run.is_some() && self.windows.get(&hwnd).is_some_and(|window| window.thread == thread) && nearest.is_none_or(|(due, _)| flashing.due < due) {
                nearest = Some((flashing.due, hwnd));
            }
        }
        nearest
    }

    /// 時刻の来た点滅を一つ打つ。描くウィンドウと枠を返す。時刻の来た点滅が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 時刻の来た点滅が無ければ `None`
    /// - 後: [`tick`] の通りに状態を進める @test(sake::guests flashex::the_default_host_matches_windows)
    pub(crate) fn tick_flash(&mut self, thread: ThreadId, now: Instant) -> Option<(Hwnd, Option<bool>)> {
        let (_, hwnd) = self.next_flash(thread).filter(|(due, _)| *due <= now)?;
        let flashing = *self.flashes.get(&hwnd)?;
        let activation = &self.desktop.activation;
        let step = tick(flashing.state, Seen { active: self.shows_active(hwnd), foreground: activation.focused() && !activation.other_app_front() });
        self.set_flashing(hwnd, step.next, (later(now, flashing.interval), flashing.interval));
        Some((hwnd, step.draws))
    }
}

/// 一つの出来事の結果を置き、描く枠を WM_NCACTIVATE で送って戻り値を返す。
fn settle(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: Step, timing: (Instant, u32)) -> Result<Reply, End> {
    ctx.dll_mut().set_flashing(hwnd, step.next, timing);
    let answer = if step.returns { LIT } else { FALSE };
    match step.draws {
        Some(lit) => send(ctx, hwnd, WM_NCACTIVATE, Arg::Value(u32::from(lit)), Arg::Value(0), Then::Value(answer)),
        None => Ok(Reply::Return(answer)),
    }
}

/// `FlashWindow(hwnd, invert)`。
///
/// # 契約
/// - 後: NULL と無いウィンドウは ERROR_INVALID_PARAMETER で 0。点滅の途中の TRUE は [`interrupt`]、FALSE は [`stop`]、他は [`flash`] の通りに状態を進め、描く枠があれば WM_NCACTIVATE を送って戻り値を返す @test(sake::guests flashw::the_default_host_matches_windows) @test(sake::guests flashoff::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Flags)) -> Result<Reply, End>)]
fn flash_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, invert): (Hwnd, Flags)) -> Result<Reply, End> {
    // NULL と壊したウィンドウは同じ答え (guest/flashw.golden の flash.null と flash.gone)。
    if ctx.dll().window(hwnd.0).is_none() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let now = ctx.now();
    let user = ctx.dll();
    let active = user.shows_active(hwnd);
    let state = user.flashing(hwnd);
    let (due, interval) = user.flashes.get(&hwnd).map(|flashing| (flashing.due, flashing.interval)).absent(Absent::NotFound, (now, DEFAULT_INTERVAL));
    let step = match state.run {
        Some(run) if invert.0 != 0 => interrupt(state, run.wants, active),
        Some(_) => stop(state, active),
        None => {
            let done = flash(state.phase, Call { invert: invert.0 != 0, active });
            Step { next: State { phase: done.next, run: None }, returns: done.returns, draws: done.draws }
        }
    };
    settle(ctx, hwnd, step, (due, interval))
}

/// `at` の FLASHWINFO。
///
/// # 契約
/// - 拒む: 読めなければ外側の `Err`、[`info`] の拒むものは内側の `None`
/// - 後: 欄の値 @test(sake::guests flashex::the_default_host_matches_windows) @test(sake::guests x64user::the_default_host_matches_windows)
fn read_info(ctx: &mut Ctx<'_, '_, User>, at: FlashInfoIn) -> Result<Result<Option<Info>, MemFault>, End> {
    let mut bytes = [0u8; WIDE_INFO];
    let size = match at.width() {
        Word::Narrow => NARROW_INFO,
        Word::Wide => WIDE_INFO,
    };
    let Some(read) = bytes.get_mut(..size) else { return Err(sake::win::state("FLASHWINFO の大きさが溢れた")) };
    if let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), at.at(), read).or_fault()? {
        return Ok(Err(fault));
    }
    Ok(Ok(info(read)))
}

/// `FlashWindowEx(info)`。
///
/// # 契約
/// - 後: 読めない番地は ERROR_NOACCESS、大きさか旗か窓が違えば ERROR_INVALID_PARAMETER で 0。止める旗は [`stop`]、他は [`start`] の通りに状態を進めて点滅を始める @test(sake::guests flashex::the_default_host_matches_windows) @test(sake::guests flashex2::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (FlashInfoIn,)) -> Result<Reply, End>)]
fn flash_window_ex(ctx: &mut Ctx<'_, '_, User>, (at,): (FlashInfoIn,)) -> Result<Reply, End> {
    let info = match read_info(ctx, at)? {
        Ok(Some(info)) => info,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE),
    };
    let Some(wanted) = asked(info.flags) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if ctx.dll().window(Hwnd(info.window).0).is_none() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let now = ctx.now();
    let user = ctx.dll();
    let active = user.shows_active(Hwnd(info.window));
    let state = user.flashing(Hwnd(info.window));
    let interval = if info.timeout == 0 { DEFAULT_INTERVAL } else { info.timeout };
    let step = match wanted {
        Asked::Stop => stop(state, active),
        Asked::Flash(wants) => start(state, wants, info.count, active),
    };
    settle(ctx, Hwnd(info.window), step, (later(now, interval), interval))
}
