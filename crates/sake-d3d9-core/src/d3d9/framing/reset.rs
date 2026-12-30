//! IDirect3DDevice9::Reset。裏の面と深度の面を作り直し、装置の状態を作ったときに戻す。

use sake_core::end::Broken;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::build::{backs, depth, surfaces};
use super::{Framing, Request, parsed, settle};
use crate::common::lives::{Cleanup, pin, unpin};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, device, device_mut, kind_mut, refused, stopped, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::object::{Kind, Private};
use crate::d3d9::present::Present;
use crate::d3d9::reset::{Held, Passed, clears_last_error, failed_words, refuses, used_interval_one};
use crate::d3d9::state::State;

#[cfg(test)]
mod tests;

/// 作り直す装置。
#[derive(Clone, Copy, Debug, Save)]
pub struct Rebuilding {
    /// 装置。
    device: u32,
    /// 0 番のスワップチェーン。
    chain: u32,
    /// 決めた設定 (窓は渡した語のまま)。
    settled: Present,
    /// 出す窓。
    window: u32,
    /// 設定の番地。
    present: Va,
    /// Reset の前に失われていたか。
    was_lost: bool,
    /// Reset の前に間隔が D3DPRESENT_INTERVAL_ONE だったことがあるか。
    used: bool,
}

/// Reset の、頼みの後にすること。
#[derive(Clone, Copy, Debug, Save)]
pub enum Waiting {
    /// 区画を取った。
    Objects(Rebuilding),
    /// 前の物を返した。
    Reclaimed(Rebuilding),
}

/// 装置 `device` の作った物のうち、アプリが参照を持ったままだと Reset を失敗させるものがあるか。`implicit` は 0 番のスワップチェーン。
///
/// # 契約
/// - 後: 参照のある物のうち [`Held::blocks_reset`] が真のものがあれば真 @test(tests::a_held_default_resource_loses_the_device)
fn blocks_reset(objects: &Table<Kind, Private>, device: u32, implicit: u32) -> bool {
    objects.into_iter().any(|(at, object)| object.refs != 0 && object.kind.owner() == Some(device) && object.kind.held(*at == implicit).is_some_and(Held::blocks_reset))
}

/// 前の状態と面の留めを外し、新しい面と状態を据える。アプリが手放した DEFAULT の資源と面は消える。
fn rebuild(objects: &mut Table<Kind, Private>, next: Rebuilding, made: &[u32]) -> Result<Cleanup<Va>, Halt> {
    let Rebuilding { device, chain, settled, window, .. } = next;
    let onto = settled.onto(window);
    let count = sake_num::host_len(onto.count);
    let (colors, rest) = made.split_at_checked(count).ok_or(Halt::Broken(Broken::State("COM の区画が足りない")))?;
    let new_backs = backs(objects, (device, chain), onto, colors)?;
    let new_depth = depth(objects, device, settled, rest)?;
    let first = new_backs.first;
    for surface in new_backs.all().into_iter().chain(new_depth).chain([first]) {
        pin(objects, surface).map_err(stopped)?;
    }
    let Kind::SwapChain(old) = kind_mut(objects, chain)? else {
        return Err(refused(D3d9Case::NotSwapChain));
    };
    old.settled = onto;
    let old_backs = core::mem::replace(&mut old.backs, new_backs).all();
    let kept = device_mut(objects, device)?;
    let old_state = core::mem::replace(&mut kept.state, State::new(new_depth.is_some(), Size { width: settled.width, height: settled.height }));
    let old_depth = core::mem::replace(&mut kept.depth, new_depth);
    let old_target = core::mem::replace(&mut kept.target, first);
    kept.palettes.clear();
    kept.counting.clear();
    kept.clip_status = [0, u32::MAX];
    kept.lost = false;
    let mut cleanup = Cleanup::default();
    for object in old_state.held().into_iter().chain(old_depth).chain([old_target]).chain(old_backs) {
        cleanup.append(unpin(objects, object).map_err(stopped)?);
    }
    Ok(cleanup)
}

/// 覚えることと最後のエラーを決め、決めた設定を書き戻して D3D_OK。
fn finish(calling: &mut Calling<'_>, Rebuilding { device, settled, present, was_lost, used, .. }: Rebuilding) -> Result<Step<Request, Waiting>, Halt> {
    device_mut(calling.objects, device)?.used_interval_one = used_interval_one(used, settled.interval);
    write_words(&mut calling.guest, present, &settled.words())?;
    let answer = if clears_last_error(Passed { was_lost, used, interval: settled.interval }) { Answer::fail(WinError::SUCCESS, D3D_OK) } else { Answer::new(D3D_OK) };
    Ok(Step::Done(answer))
}

/// IDirect3DDevice9::Reset。
pub struct Reset;

impl Operation for Reset {
    type Args = (ComObject, Va);
    type State<'a> = Framing<'a>;
    type Ask = Request;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 装置でない、測っていない設定、無い窓、書けない設定なら止まる
    /// - 後: 拒む設定か、参照を持ったままの物があれば、装置は失われて INVALIDCALL で、設定は [`failed_words`] を書き戻す。他は新しい面の区画を頼む。読めない設定ならアクセス違反の例外 @test(tests::a_held_default_resource_loses_the_device)
    fn start(state: Framing<'_>, (this, present): Self::Args) -> Result<Step<Request, Waiting>, Halt> {
        let Framing { mut calling, tables, windows, .. } = state;
        let found = device(calling.objects, this.0)?;
        let (chain, focus, was_lost, used) = (found.chain, found.focus(), found.lost, found.used_interval_one);
        let words: [u32; 14] = calling.guest.words(present)?;
        if refuses(&words) || blocks_reset(calling.objects, this.0, chain) {
            device_mut(calling.objects, this.0)?.lost = true;
            let [_, _, _, display] = tables.display_mode;
            write_words(&mut calling.guest, present, &failed_words(words, display))?;
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let (window, settled) = settle(windows, tables, parsed(words)?, focus)?;
        let next = Rebuilding { device: this.0, chain, settled, window, present, was_lost, used };
        Ok(Step::Ask(Request::Objects(surfaces(settled).collect()), Waiting::Objects(next)))
    }

    /// # 契約
    /// - 後: 状態・パレット・裏の面・深度の面を作り直して前の物を返し、決めた設定を書き戻して D3D_OK @test(tests::a_reset_rebuilds_the_surfaces)
    fn resume(mut state: Framing<'_>, waiting: Waiting, made: Vec<u32>) -> Result<Step<Request, Waiting>, Halt> {
        match waiting {
            Waiting::Objects(next) => {
                let cleanup = rebuild(state.calling.objects, next, &made)?;
                Ok(Step::Ask(Request::Reclaim(cleanup), Waiting::Reclaimed(next)))
            }
            Waiting::Reclaimed(next) => finish(&mut state.calling, next),
        }
    }
}
