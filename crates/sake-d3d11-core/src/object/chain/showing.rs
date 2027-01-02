//! IDXGISwapChain::Present と ResizeTarget。

use core::num::NonZeroU64;

use kome::{Deadline, Instant, WaitMode};
use sake_raster::geom::Size;
use sake_raster::shown::{Filter, Shaded, Stretch};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait};

use super::pacing::Frame;
use super::spec::{ALLOW_TEARING, flips, order};
use super::{INVALID_CALL, Screen, Seen, buffer_of, chain_mut, chain_of, window};
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};
use crate::object::contents::whole;
use crate::object::lookup::{missing, object_of};
use crate::object::watching::Watching;
use crate::object::Kind;

/// DXGI_PRESENT_TEST。
const TEST: u32 = 1;
/// DXGI_PRESENT_ALLOW_TEARING。
const TEARING: u32 = 0x200;
/// 待つ垂直の帰線の数の上限。
const MOST_INTERVAL: u32 = 4;

/// Present の途中。持つのは鎖。
#[derive(Clone, Copy, Debug, Save)]
pub enum Presenting {
    /// 窓の見え方を待つ。
    Facing {
        /// 鎖。
        chain: Id,
        /// 待つ垂直の帰線の数。
        interval: u32,
    },
    /// 面を見せるのを待つ。
    Showing {
        /// 鎖。
        chain: Id,
        /// 待つ垂直の帰線の数。
        interval: u32,
    },
    /// 垂直の帰線を待つ。
    Waiting,
}

/// Present の借りる状態。
pub struct Presenter<'a> {
    /// オブジェクトの表とゲストのメモリ。
    pub watching: Watching<'a>,
    /// 今の時刻。
    pub now: Instant,
    /// 画面の更新の速さ (Hz)。
    pub refresh: u32,
}

type Presented = Result<Step<Screen, Presenting>, Halt>;

/// 順に入れ替える出し方の鎖の装置の、出すのを待つ画面の数の上限。
fn latency(objects: &Objects<Kind>, chain: Id) -> Result<usize, Halt> {
    let device = objects.above(chain, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("鎖の装置が無い"))?;
    let Kind::Device(device) = &object_of(objects, device)?.kind else { return Err(missing("装置でないオブジェクト")) };
    usize::try_from(device.latency).map_err(|_| missing("出すのを待つ画面の数"))
}

/// 呼んだ関数へ戻る前に見えていなければならない画面 (何枚前か)。待たなければ `None`。
///
/// 順に入れ替える出し方は装置の上限の枚数前、写す出し方は間隔 0 なら待たず、表示中の窓では 1 枚前、隠れた窓では出した画面。
fn awaited(objects: &Objects<Kind>, id: Id, (interval, visible): (u32, bool)) -> Result<Option<usize>, Halt> {
    let Kind::SwapChain(chain) = &object_of(objects, id)?.kind else { return Err(missing("鎖でないオブジェクト")) };
    if flips(chain.desc[9]) {
        return Ok(Some(latency(objects, id)?).filter(|&depth| depth != 0));
    }
    Ok((interval != 0).then_some(usize::from(visible)))
}

/// 画面を並べて、出した数を一つ増やす。待つ垂直の帰線があれば待ってから、最後のエラーを 0 にして S_OK。
fn presented(state: Presenter<'_>, id: Id, shown: (u32, bool)) -> Presented {
    let Presenter { watching, now, refresh } = state;
    let depth = awaited(watching.objects, id, shown)?;
    let period = 1_000_000_000u64.checked_div(u64::from(refresh)).and_then(NonZeroU64::new).ok_or_else(|| missing("画面の更新の速さ"))?;
    let chain = chain_mut(watching.objects, id)?;
    chain.presents = chain.presents.wrapping_add(1);
    chain.queued.push(Frame { interval: shown.0, now: now.nanos(), period });
    match depth.map(|depth| chain.queued.shown(depth)).filter(|&wake| wake > now.nanos()) {
        Some(wake) => {
            let wait = Wait { signals: Signals::None, mode: WaitMode::Any, deadline: Deadline::At(Instant::from_nanos(wake)), alertable: false };
            Ok(Step::Ask(Screen::Wait(wait), Presenting::Waiting))
        }
        None => Ok(done()),
    }
}

/// 出し終えた答え (S_OK、最後のエラーは 0)。
const fn done() -> Step<Screen, Presenting> {
    Step::Done(Answer::fail(WinError::SUCCESS, 0))
}

/// IDXGISwapChain::Present。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗、MaximumFrameLatency が 0 の装置の順に入れ替える鎖で帰線を待つ、ウィンドウが無い
/// - 後: 待つ数が 4 より大きければ DXGI_ERROR_INVALID_CALL、DXGI_PRESENT_TEST は何もせず S_OK (どちらも最後のエラーを変えない)。DXGI_PRESENT_ALLOW_TEARING は、その旗で作った鎖が帰線を待たず試しでもない時だけで、他は DXGI_ERROR_INVALID_CALL。他は見えるウィンドウなら裏の面の画素を見せ (中の寸法が違えば [`Stretch`] で伸ばす)、出した数を一つ増やし、[`super::pacing`] の時刻まで待って S_OK、最後のエラーは 0。裏の面の中身と結び付けは残る @test(sake_d3d11_core::object::chain::tests::only_a_fitting_window_is_shown) @test(sake_d3d11_core::object::chain::tests::a_present_waits_for_the_retrace) @test(sake::guests d3d11swap::the_default_host_matches_windows) @test(sake::guests d3d11vsync::the_default_host_matches_windows) @test(sake::guests d3d11stretch::the_default_host_matches_windows)
pub struct Present;

impl Operation for Present {
    type Args = (ComObject, Number, Flags);
    type State<'a> = Presenter<'a>;
    type Ask = Screen;
    type Next = Presenting;

    fn start(state: Presenter<'_>, (this, interval, flags): Self::Args) -> Presented {
        let objects = &*state.watching.objects;
        let (id, chain) = chain_of(objects, this)?;
        if flags.0 & !(TEST | TEARING) != 0 {
            return Err(Halt::Refused(D3d11CoreCase::PresentFlags.into()));
        }
        if flags.0 & TEARING != 0 {
            // 裂けを許して出せるのは、その旗の鎖が帰線を待たずに窓へ出す時だけ。
            if flags.0 != TEARING || interval.0 != 0 || chain.desc[11] & ALLOW_TEARING == 0 {
                return Ok(Step::Done(Answer::new(INVALID_CALL)));
            }
            if chain.restore.is_some() || chain.full[4] == 0 {
                return Err(Halt::Refused(D3d11CoreCase::PresentFlags.into()));
            }
        }
        if interval.0 > MOST_INTERVAL {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        if flags.0 == TEST {
            return Ok(Step::Done(Answer::new(0)));
        }
        if interval.0 != 0 && flips(chain.desc[9]) && latency(objects, id)? == 0 {
            return Err(Halt::Refused(D3d11CoreCase::ZeroLatency.into()));
        }
        Ok(Step::Ask(Screen::Face(chain.window), Presenting::Facing { chain: id, interval: interval.0 }))
    }

    fn resume(mut state: Presenter<'_>, next: Presenting, seen: Seen) -> Presented {
        match next {
            Presenting::Facing { chain: id, interval } => {
                let (visible, size) = window(seen)?;
                if !visible {
                    return presented(state, id, (interval, false));
                }
                let objects = &*state.watching.objects;
                let Kind::SwapChain(chain) = &object_of(objects, id)?.kind else { return Err(missing("鎖でないオブジェクト")) };
                let (hwnd, [width, height, format, ..]) = (chain.window, chain.desc);
                // 中の無い窓には何も見えない。
                if size.contains(&0) {
                    return presented(state, id, (interval, true));
                }
                let effect = chain.desc[9];
                let order = order(format).map_err(|_| missing("鎖の裏の面の形"))?;
                let buffer = buffer_of(objects, id)?;
                let contents = whole(objects, &mut state.watching.guest, buffer)?;
                let face = if size == [width, height] {
                    Shaded::new(contents, order)
                } else {
                    let filter = if flips(effect) { Filter::Linear } else { Filter::Nearest };
                    let [from, to] = [[width, height], size].map(|[width, height]| Size { width, height });
                    Shaded::stretched(contents, order, Stretch { from, to, filter })
                };
                Ok(Step::Ask(Screen::Show { window: hwnd, face: Box::new(face) }, Presenting::Showing { chain: id, interval }))
            }
            Presenting::Showing { chain, interval } => presented(state, chain, (interval, true)),
            Presenting::Waiting => Ok(done()),
        }
    }
}

/// ResizeTarget の途中。続きは無い (窓の手続きが済めば呼んだ関数へ戻る)。
#[derive(Clone, Copy, Debug, Save)]
pub struct Targeting;

/// IDXGISwapChain::ResizeTarget。
///
/// # 契約
/// - 拒む: 鎖でない、読めない説明、測っていないウィンドウの形
/// - 後: 説明が NULL なら DXGI_ERROR_INVALID_CALL。他はウィンドウの中の寸法が説明の大きさになるように SetWindowPos と同じ列でウィンドウを置いて S_OK @test(sake_d3d11_core::object::chain::tests::only_a_fitting_window_is_shown) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct ResizeTarget;

impl Operation for ResizeTarget {
    type Args = (ComObject, Va);
    type State<'a> = Watching<'a>;
    type Ask = Screen;
    type Next = Targeting;

    fn start(mut state: Watching<'_>, (this, mode): Self::Args) -> Result<Step<Screen, Targeting>, Halt> {
        let hwnd = chain_of(state.objects, this)?.1.window;
        if mode.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        let [width, height, ..] = state.guest.words::<7>(mode)?;
        Ok(Step::Ask(Screen::Resize { window: hwnd, size: [width, height] }, Targeting))
    }

    fn resume(_: Watching<'_>, _: Targeting, _: Seen) -> Result<Step<Screen, Targeting>, Halt> {
        Err(missing("窓の寸法を変えた後の続きは無い"))
    }
}
