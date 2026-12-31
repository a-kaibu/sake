//! CreateSurface と DuplicateSurface: 決めた計画 ([`crate::planning::plan`]) のとおりに面を作る。画素のメモリを確保し、連鎖やミップマップの面をつなぐ。

mod duplicate;
mod recipe;
mod table;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_raster::geom::Size;
use sake_raster::surface::plane::Plane;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{CO_E_NOTINITIALIZED, DD_OK, DDERR_NOCOOPERATIVELEVELSET, DDERR_PRIMARYSURFACEALREADYEXISTS, E_INVALIDARG};
use crate::create::NewFace;
use crate::device7::broken;
use crate::directdraw::mode::Shown;
use crate::display::Depth;
use crate::faces::DrawVersion;
use crate::planning::{Body, Group, Plan, plan, root_plane, shaded};
use crate::planes::Backing;
use crate::release::Free;
use crate::wire::{DESC_LEN, Layout as _, SurfaceDesc};
use recipe::Recipe;

pub use duplicate::{DuplicateSurface, Duplicating};

/// 面を作る関数が外に頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Build {
    /// 画面の大きさ。
    Screen,
    /// 表から外したものを返す。
    Free(Vec<Free>),
    /// このバイト数を覆う、面の画素のページ。
    Pages(u32),
    /// インターフェイスの区画を一つ作る。
    Object(NewFace),
}

/// [`Build`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Built {
    /// 画面の大きさ。
    Screen(Size<i32>),
    /// 返した。
    Freed,
    /// 確保した画素のページ。
    Pages(Backing),
    /// 作った区画の番地。
    Object(u32),
}

impl Ask for Build {
    type Reply = Built;
}

/// 読んだ引数と、決めた計画。
#[derive(Clone, Debug, Save)]
pub struct Order {
    this: u32,
    out: Va,
    plan: Plan,
}

/// 待っている答えの続き。
#[derive(Clone, Debug, Save)]
pub enum Making {
    /// 表示の層の主面を手放した後。
    Freeing(Order),
    /// 画面の大きさを聞いた後。
    Sizing(Order),
    /// 面を一つずつ作っている。
    Surfaces(Recipe),
}

/// CreateSurface。記述は、作る面の版の形。
///
/// 記述の大きさが違えば E_INVALIDARG。ほかは出力先に NULL を書いて、[`plan`] のエラー、協調レベルを決める前の面は DDERR_NOCOOPERATIVELEVELSET、
/// 二つ目の主面は DDERR_PRIMARYSURFACEALREADYEXISTS。作れば、作ったインターフェイスのものにして (主面なら本体に覚えて)、その番地を書いて DD_OK。
pub struct CreateSurface;

/// 版 `version` の形の記述を読む。大きさの欄が違えば `None`。
fn described(state: &mut Surfaces<'_>, desc: Va, version: DrawVersion) -> Result<Option<SurfaceDesc>, Halt> {
    let size = version.surface().form().size();
    if state.words::<1>(desc)? != [size] {
        return Ok(None);
    }
    // DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並びなので、後ろの欄を 0 にして読む。
    let mut bytes = state.read(desc, host_len(size))?;
    bytes.resize(host_len(DESC_LEN), 0);
    Ok(Some(SurfaceDesc::read(&bytes).ok_or(broken("構造体の長さ"))?))
}

/// 主面がもうあるか。表示の層の参照だけで残る主面は、手放して作り直せる (手放したものは `freed` へ)。
fn occupied(state: &mut Surfaces<'_>, this: u32, freed: &mut Vec<Free>) -> Result<bool, Halt> {
    let device = state.table.directdraw(this)?;
    let Some(primary) = device.primary else { return Ok(false) };
    let alone = device.display.held == Some(primary) && state.table.objects.get(&primary).is_some_and(|object| object.refs == 1);
    if alone {
        state.table.directdraw_mut(this)?.display.held = None;
        state.table.release(ComObject(primary), 1, freed)?;
    }
    Ok(!alone)
}

/// 出力先に NULL を書いて `value` を返す。
fn refused(state: &mut Surfaces<'_>, out: Va, value: u32) -> Result<Step<Build, Making>, Halt> {
    state.put_words(out, &[0])?;
    Ok(Step::Done(Answer::new(value)))
}

impl Operation for CreateSurface {
    type Args = (ComObject, Va, Va, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = Build;
    type Next = Making;

    fn start(mut state: Surfaces<'_>, (this, desc, out, outer): Self::Args) -> Result<Step<Build, Making>, Halt> {
        if state.table.uninitialized(this.0) {
            return Ok(Step::Done(Answer::new(CO_E_NOTINITIALIZED)));
        }
        let version = state.table.draw_version(this.0)?;
        if outer.0 != 0 {
            return Err(Halt::Refused(DdrawCase::Aggregation.into()));
        }
        let Some(desc) = described(&mut state, desc, version)? else { return Ok(Step::Done(Answer::new(E_INVALIDARG))) };
        let device = state.table.directdraw(this.0)?;
        let (level, exclusive) = (device.level, device.exclusive);
        let depth = device.display.mode.map(|shown| Depth::of(shown.mode.2)).absent(Absent::Unset, Depth::True);
        let plan = match plan(version, &desc, exclusive) {
            Ok(plan) => shaded(plan, &desc, depth),
            Err(error) => return refused(&mut state, out, error),
        };
        if level.is_none() {
            return refused(&mut state, out, DDERR_NOCOOPERATIVELEVELSET);
        }
        let order = Order { this: this.0, out, plan };
        let mut freed = Vec::new();
        if order.plan.body == Body::Screen && occupied(&mut state, this.0, &mut freed)? {
            return refused(&mut state, out, DDERR_PRIMARYSURFACEALREADYEXISTS);
        }
        Ok(if freed.is_empty() { Step::Ask(Build::Screen, Making::Sizing(order)) } else { Step::Ask(Build::Free(freed), Making::Freeing(order)) })
    }

    fn resume(state: Surfaces<'_>, making: Making, built: Built) -> Result<Step<Build, Making>, Halt> {
        match (making, built) {
            (Making::Freeing(order), Built::Freed) => Ok(Step::Ask(Build::Screen, Making::Sizing(order))),
            (Making::Sizing(order), Built::Screen(screen)) => {
                let plane = order.plane(&state, screen)?;
                Recipe::new(order, plane)?.advance(state)
            }
            (Making::Surfaces(recipe), built) => recipe.told(state, built),
            (Making::Freeing(_) | Making::Sizing(_), Built::Freed | Built::Screen(_) | Built::Pages(_) | Built::Object(_)) => Err(broken("頼んでいない答え")),
        }
    }
}

impl Order {
    /// 根の面の画素の並び。主面は、表示モードを決めていればその大きさ、なければ画面の大きさで、表示の深さの形式。
    fn plane(&self, state: &Surfaces<'_>, screen: Size<i32>) -> Result<Plane, Halt> {
        if self.plan.body != Body::Screen {
            return root_plane(screen, &self.plan);
        }
        if let Some(Shown { mode: (width, height, bits), .. }) = state.table.directdraw(self.this)?.display.mode {
            return Plane::surface(Size { width, height }, Depth::of(bits).format()).ok_or(broken("画面の大きさ"));
        }
        let width = u32::try_from(screen.width).map_err(|_| broken("画面の幅"))?;
        let height = u32::try_from(screen.height).map_err(|_| broken("画面の高さ"))?;
        Plane::surface(Size { width, height }, Depth::True.format()).ok_or(broken("画面の大きさ"))
    }
}

/// 全て作り終えた後の戻り値。実機: IDirect3D を作ると最後のエラーは 0 になる (guest/ddshare.golden)。
const fn finished(made_direct3d: bool) -> Answer {
    if made_direct3d { Answer::fail(WinError::SUCCESS, DD_OK) } else { Answer::new(DD_OK) }
}

/// 連鎖の輪 (一つの面と組なら根の面だけ)。
fn ring(state: &Surfaces<'_>, group: Group, root: u32) -> Result<Vec<u32>, Halt> {
    match group {
        Group::Chain(_) => state.table.ring(root),
        Group::One | Group::Parts { .. } => Ok(vec![root]),
    }
}
