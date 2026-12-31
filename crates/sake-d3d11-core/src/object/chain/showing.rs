//! IDXGISwapChain::Present と ResizeTarget。

use sake_raster::shown::Shaded;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::spec::order;
use super::{INVALID_CALL, Screen, Seen, buffer_of, chain_mut, chain_of, window};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::object::contents::whole;
use crate::object::lookup::{missing, object_of};
use crate::object::watching::Watching;
use crate::object::Kind;

/// DXGI_PRESENT_TEST。
const TEST: u32 = 1;
/// 待つ垂直の帰線の数の上限。
const MOST_INTERVAL: u32 = 4;

/// Present の途中。持つのは鎖。
#[derive(Clone, Copy, Debug, Save)]
pub enum Presenting {
    /// 窓の見え方を待つ。
    Facing(Id),
    /// 面を見せるのを待つ。
    Showing(Id),
}

type Presented = Result<Step<Screen, Presenting>, Halt>;

/// 出した数を一つ増やして、最後のエラーを 0 にして S_OK。
fn presented(state: Watching<'_>, chain: Id) -> Presented {
    let chain = chain_mut(state.objects, chain)?;
    chain.presents = chain.presents.wrapping_add(1);
    Ok(Step::Done(Answer::fail(WinError::SUCCESS, 0)))
}

/// IDXGISwapChain::Present。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗、垂直の帰線を待つ、見えるウィンドウの中の寸法が裏の面と違う、ウィンドウが無い
/// - 後: 待つ数が 4 より大きければ DXGI_ERROR_INVALID_CALL、DXGI_PRESENT_TEST は何もせず S_OK (どちらも最後のエラーを変えない)。他は見えるウィンドウなら裏の面の画素を見せ、出した数を一つ増やして S_OK、最後のエラーは 0。裏の面の中身と結び付けは残る @test(sake_d3d11_core::object::chain::tests::only_a_fitting_window_is_shown) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct Present;

impl Operation for Present {
    type Args = (ComObject, Number, Flags);
    type State<'a> = Watching<'a>;
    type Ask = Screen;
    type Next = Presenting;

    fn start(state: Watching<'_>, (this, interval, flags): Self::Args) -> Presented {
        let (id, chain) = chain_of(state.objects, this)?;
        if flags.0 & !TEST != 0 {
            return Err(Halt::Refused(D3d11CoreCase::PresentFlags.into()));
        }
        if interval.0 > MOST_INTERVAL {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        if flags.0 == TEST {
            return Ok(Step::Done(Answer::new(0)));
        }
        if interval.0 != 0 {
            return Err(Halt::Refused(D3d11CoreCase::VerticalWait.into()));
        }
        Ok(Step::Ask(Screen::Face(chain.window), Presenting::Facing(id)))
    }

    fn resume(mut state: Watching<'_>, next: Presenting, seen: Seen) -> Presented {
        match next {
            Presenting::Facing(id) => {
                let (visible, size) = window(seen)?;
                if !visible {
                    return presented(state, id);
                }
                let Kind::SwapChain(chain) = &object_of(state.objects, id)?.kind else { return Err(missing("鎖でないオブジェクト")) };
                let (hwnd, [width, height, format, ..]) = (chain.window, chain.desc);
                if size != [width, height] {
                    return Err(Halt::Refused(D3d11CoreCase::ChainStretch.into()));
                }
                let order = order(format).map_err(|_| missing("鎖の裏の面の形"))?;
                let buffer = buffer_of(state.objects, id)?;
                let face = Box::new(Shaded::new(whole(state.objects, &mut state.guest, buffer)?, order));
                Ok(Step::Ask(Screen::Show { window: hwnd, face }, Presenting::Showing(id)))
            }
            Presenting::Showing(id) => presented(state, id),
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
