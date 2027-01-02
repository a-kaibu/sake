//! 裏の面の入れ替え: gdi32 の SwapBuffers と、wgl の三つの入れ替え。
//!
//! 裏の面がそのままウィンドウに写り、裏の面は同じまま残る (guest/glshare.golden)。入れ替えの知らせ (glAddSwapHintRectWIN) があれば、
//! 知らせた四角の中だけを写す (guest/wglext.golden)。

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_gdi32_core::dc::Hgdi;
use sake_core::end::Broken;
use sake_geom::Size;
use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::portable::PointerList;
use sake_winapi::word::Word;
use sake_winapi::args::{DataLength, GlBits};
use sake_winapi::error::WinError;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::calls::{Wgl, win_error};
use super::surfacing::{Surfaced, Surfacing};
use crate::cases::GlCase;
use crate::frame::Plane;
use crate::surface::{self, Aim, MAIN_PLANE, Seen, Target};

#[cfg(test)]
mod tests;

/// wglSwapMultipleBuffers が一度に受け付ける数 (WGL_SWAPMULTIPLE_MAX)。
const MOST_SWAPS: u32 = 16;

/// 入れ替えの途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Turn {
    /// 並びの番地 (一つだけの関数は読まない)。
    swaps: PointerList,
    /// 並びの数。
    count: u32,
    /// 今の番目。
    index: u32,
    /// 成功した番目のビット。
    done: u32,
    /// 今の DC。
    dc: u32,
    /// 今の面のビット。
    planes: u32,
    /// 今の DC の答え。
    value: u32,
    /// 今の DC の最後のエラー。
    error: Option<WinError>,
    /// 待っている頼み。
    wait: Wait,
}

/// 待っている頼み。
#[derive(Clone, Copy, Debug, Save)]
enum Wait {
    /// DC が何か。
    Aim,
    /// 知らせのある入れ替えの、前の面の行。
    Read {
        /// 描く先。
        target: Target,
        /// 描く先の高さ。
        height: u32,
    },
    /// 行の書き込み。
    Write,
    /// 並びの中の失敗の最後のエラー。
    Fail,
}

/// 入れ替えの関数の種類。
pub trait Swapper: Debug + 'static {
    /// 関数の名前。
    const API: &'static str;
    /// 引数の組。
    type Args: PortableArgs;

    /// 初めの途中。引数だけで決まる答えなら `Err`。
    ///
    /// # Errors
    ///
    /// 並びを調べずに返す答え。
    fn begin(args: Self::Args) -> Result<Turn, Answer>;

    /// DC の様子と面のビットからの答え。消した DC は測っていないので `None`。
    fn answer(seen: Seen, planes: u32) -> Option<surface::Answer>;

    /// 並びを持つか。
    const LISTED: bool = false;

    /// 終えた後、opengl32 が載っていなければ状態を捨てるか。
    const BORROWED: bool = false;
}

const fn one(dc: Hgdi, planes: u32) -> Turn {
    Turn { swaps: PointerList { at: Va::new(0), width: Word::Narrow }, count: 1, index: 0, done: 0, dc: dc.0, planes, value: 0, error: None, wait: Wait::Aim }
}

/// gdi32 の SwapBuffers。
#[derive(Debug)]
pub struct Borrowed;

impl Swapper for Borrowed {
    const API: &'static str = "SwapBuffers";
    const BORROWED: bool = true;
    type Args = (Hgdi,);

    fn begin((dc,): (Hgdi,)) -> Result<Turn, Answer> {
        Ok(one(dc, MAIN_PLANE))
    }

    fn answer(seen: Seen, _planes: u32) -> Option<surface::Answer> {
        seen.swap()
    }
}

/// wglSwapBuffers。
#[derive(Debug)]
pub struct Buffers;

impl Swapper for Buffers {
    const API: &'static str = "wglSwapBuffers";
    type Args = (Hgdi,);

    fn begin((dc,): (Hgdi,)) -> Result<Turn, Answer> {
        Ok(one(dc, MAIN_PLANE))
    }

    fn answer(seen: Seen, _planes: u32) -> Option<surface::Answer> {
        seen.swap()
    }
}

/// wglSwapLayerBuffers。
#[derive(Debug)]
pub struct Layers;

impl Swapper for Layers {
    const API: &'static str = "wglSwapLayerBuffers";
    type Args = (Hgdi, GlBits);

    fn begin((dc, planes): (Hgdi, GlBits)) -> Result<Turn, Answer> {
        Ok(one(dc, planes.0))
    }

    fn answer(seen: Seen, planes: u32) -> Option<surface::Answer> {
        seen.swap_layers(planes)
    }
}

/// wglSwapMultipleBuffers。16 を超える数は 0 と ERROR_INVALID_FUNCTION。
#[derive(Debug)]
pub struct Multiple;

impl Swapper for Multiple {
    const API: &'static str = "wglSwapMultipleBuffers";
    const LISTED: bool = true;
    type Args = (DataLength, PointerList);

    fn begin((count, swaps): (DataLength, PointerList)) -> Result<Turn, Answer> {
        if count.0 > MOST_SWAPS {
            return Err(Answer::fail(WinError::INVALID_FUNCTION, 0));
        }
        Ok(Turn { count: count.0, swaps, ..one(Hgdi(0), 0) })
    }

    fn answer(seen: Seen, planes: u32) -> Option<surface::Answer> {
        seen.swap_one(planes)
    }
}

/// 裏の面の入れ替えの関数。
#[derive(Debug)]
pub struct Swap<T: Swapper>(PhantomData<T>);

type Stepped = Result<Step<Surfacing, Turn>, Halt>;

const fn ask(ask: Surfacing, turn: Turn, wait: Wait) -> Step<Surfacing, Turn> {
    Step::Ask(ask, Turn { wait, ..turn })
}

/// 番目 `turn.index` を始める。並びを読み終えていれば答える。
fn next<T: Swapper>(state: &mut Wgl<'_>, turn: Turn) -> Stepped {
    if turn.index >= turn.count {
        if T::BORROWED && !state.loaded {
            state.driver.unload();
        }
        let answer = match turn.error {
            Some(error) if !T::LISTED => Answer::fail(error, turn.value),
            Some(_) | None => Answer::new(if T::LISTED { turn.done } else { turn.value }),
        };
        return Ok(Step::Done(answer));
    }
    if !T::LISTED {
        return Ok(ask(Surfacing::Aim(Hgdi(turn.dc)), turn, Wait::Aim));
    }
    // WGLSWAP は番地の幅の欄二つ分 (DC と旗)。
    let field = turn.index.wrapping_mul(2);
    let dc = u32::from_le_bytes(state.guest.read::<4>(turn.swaps.slot(field))?);
    let planes = u32::from_le_bytes(state.guest.read::<4>(turn.swaps.slot(field.wrapping_add(1)))?);
    let turn = Turn { dc, planes, ..turn };
    Ok(ask(Surfacing::Aim(Hgdi(turn.dc)), turn, Wait::Aim))
}

/// 今の番目が済んだ。失敗していれば最後のエラーにし、次へ進む。
fn settled<T: Swapper>(state: &mut Wgl<'_>, turn: Turn) -> Stepped {
    if !T::LISTED {
        return next::<T>(state, Turn { index: turn.count, ..turn });
    }
    let done = turn.done | turn.value.unbounded_shl(turn.index);
    match turn.error {
        Some(error) => Ok(ask(Surfacing::Fail(error), Turn { done, ..turn }, Wait::Fail)),
        None => next::<T>(state, Turn { done, index: turn.index.saturating_add(1), ..turn }),
    }
}

/// 面 `plane` の行 `rows` を DC に書く。書く行が無ければそのまま済む。
fn show<T: Swapper>(state: &mut Wgl<'_>, turn: Turn, (target, plane): (Target, Plane), rows: core::ops::Range<u32>) -> Stepped {
    let lines = match state.driver.surface(target) {
        Some(frame) => frame.lines(plane, rows.clone()),
        None => Vec::new(),
    };
    if lines.is_empty() {
        return settled::<T>(state, turn);
    }
    Ok(ask(Surfacing::Write { api: T::API, dc: Hgdi(turn.dc), first: rows.start, rows: lines }, turn, Wait::Write))
}

/// DC が `aim` のときの、今の番目の答えと、入れ替える描く先。
fn aimed<T: Swapper>(state: &mut Wgl<'_>, turn: Turn, aim: Aim) -> Stepped {
    let seen = state.driver.seen(aim);
    let answer = T::answer(seen, turn.planes).ok_or(Halt::Refused(GlCase::EndedDc.into()))?;
    let turn = Turn { value: answer.value, error: answer.error.map(win_error), ..turn };
    let (Some(target), Seen::Live { chosen: Some(number), .. }, Aim::Live { size: (width, height), .. }) = (seen.turned(turn.planes), seen, aim) else {
        return settled::<T>(state, turn);
    };
    state.driver.fit(target, number, Size { width, height });
    if !state.driver.hinted(target) {
        return show::<T>(state, turn, (target, Plane::Back), 0..height);
    }
    if height == 0 {
        return present::<T>(state, turn, (target, height), Vec::new());
    }
    Ok(ask(Surfacing::Read { api: T::API, dc: Hgdi(turn.dc), rows: 0..height }, turn, Wait::Read { target, height }))
}

/// 前の面の行 `held` を読んだので、知らせた四角だけを写して書く。知らせがどれも窓に掛からなければ裏の面の全面を書く。
fn present<T: Swapper>(state: &mut Wgl<'_>, turn: Turn, (target, height): (Target, u32), held: Vec<Vec<u32>>) -> Stepped {
    let hints = state.driver.take_hints(target);
    let presented = state.driver.surface_mut(target).and_then(|frame| {
        frame.seat(0..height, held);
        frame.present(&hints)
    });
    match presented {
        Some(rows) => show::<T>(state, turn, (target, Plane::Front), rows),
        None => show::<T>(state, turn, (target, Plane::Back), 0..height),
    }
}

impl<T: Swapper> Operation for Swap<T> {
    type Args = T::Args;
    type State<'a> = Wgl<'a>;
    type Ask = Surfacing;
    type Next = Turn;

    fn start(mut state: Wgl<'_>, args: T::Args) -> Stepped {
        match T::begin(args) {
            Ok(turn) => next::<T>(&mut state, turn),
            Err(answer) => Ok(Step::Done(answer)),
        }
    }

    fn resume(mut state: Wgl<'_>, turn: Turn, replied: Surfaced) -> Stepped {
        match (turn.wait, replied) {
            (Wait::Aim, Surfaced::Aim(aim)) => aimed::<T>(&mut state, turn, aim.ok_or(Halt::Refused(GlCase::WholeWindowDc.into()))?),
            (Wait::Read { target, height }, Surfaced::Rows(held)) => present::<T>(&mut state, turn, (target, height), held),
            (Wait::Write, Surfaced::Written) => settled::<T>(&mut state, turn),
            (Wait::Fail, Surfaced::Written) => next::<T>(&mut state, Turn { index: turn.index.saturating_add(1), ..turn }),
            (Wait::Aim | Wait::Read { .. } | Wait::Write | Wait::Fail, _) => Err(Halt::Broken(Broken::State("頼みと違う答えが返った"))),
        }
    }
}
