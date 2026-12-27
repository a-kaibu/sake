//! Flip の連鎖と Flip。

use sake_ddraw_core::sizes::turned;
use sake::win::args::{ComObject, Flags};
use crate::ddraw::cases::DdrawCase;
use super::screen::present;
use super::api::*;
use super::refs::core_of;
use super::{Chain, DDSCAPS_PRIMARYSURFACE, Kind};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 連鎖の次の面 (連鎖でなければ `None`)。
fn chain_next(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    match surface(ctx.dll(), api, this)?.chain {
        Chain::Front { next, backs: _ } | Chain::Back { next } => Ok(Some(next)),
        Chain::None | Chain::Whole { .. } | Chain::Part { .. } => Ok(None),
    }
}

/// 連鎖の面を先頭から輪の順に集める。
pub(super) fn chain_ring(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, front: u32) -> Result<Vec<u32>, End> {
    let mut ring = vec![front];
    let mut at = chain_next(ctx, api, front)?;
    while let Some(addr) = at {
        if addr == front || ring.len() >= 64 {
            break;
        }
        ring.push(addr);
        at = chain_next(ctx, api, addr)?;
    }
    Ok(ring)
}

/// 連鎖の先頭でなければ (連鎖でない面・裏の面) DDERR_NOTFLIPPABLE。目標は連鎖の裏の面でなければ。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn flip(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, flags): (ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::Flip";
    use super::api::{DDERR_NOEXCLUSIVEMODE, DDERR_NOTFLIPPABLE, DDFLIP_EVEN, DDFLIP_INTERVAL2, DDFLIP_NOVSYNC, DDFLIP_ODD, DDFLIP_WAIT};
    // 実機: DDFLIP_* の組み合わせは待ちや同期の制御で、描画の意味は変わらない。
    let known = DDFLIP_WAIT | DDFLIP_EVEN | DDFLIP_ODD | DDFLIP_NOVSYNC | DDFLIP_INTERVAL2;
    if flags.0 & !known != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlipFlags));
    }
    // 実機: Flip は連鎖の先頭で呼ぶ。裏の面や連鎖でない面では DDERR_NOTFLIPPABLE。
    let (backs, owner, primary) = match surface(ctx.dll(), API, this.0)?.chain {
        Chain::Front { backs, .. } => {
            let surface = surface(ctx.dll(), API, this.0)?;
            (backs, surface.owner.face, surface.is(DDSCAPS_PRIMARYSURFACE))
        }
        Chain::Back { .. } | Chain::None | Chain::Whole { .. } | Chain::Part { .. } => return Ok(Reply::Return(DDERR_NOTFLIPPABLE)),
    };
    if primary && !device(ctx.dll(), API, owner)?.exclusive {
        return Ok(Reply::Return(DDERR_NOEXCLUSIVEMODE));
    }
    let ring = chain_ring(ctx, API, core_of(ctx.dll(), this.0))?;
    let target = core_of(ctx.dll(), target.0);
    let expected = usize::try_from(backs.checked_add(1).ok_or(state("連鎖の裏の面の数"))?).map_err(|_| state("連鎖の裏の面の数"))?;
    if ring.len() != expected {
        return Err(state("連鎖の輪が壊れている"));
    }
    // 進める数: 目標なしなら 1。目標は連鎖の裏の面でなければならない (先頭自身や連鎖の外も失敗)。
    let steps = if target == 0 {
        1
    } else {
        match ring.iter().position(|addr| *addr == target) {
            Some(position) if position != 0 => position,
            _ => return Ok(Reply::Return(DDERR_NOTFLIPPABLE)),
        }
    };
    // 画素の記憶を回転させる: 各面は `steps` 先の面の画素を受け取る (実機はページの対応付けの入れ換え)。
    // 先に全ての面を確かめてから変える (変え始めてから失敗で抜けない)。
    let mut backings = Vec::new();
    for addr in &ring {
        backings.push(surface(ctx.dll(), API, *addr)?.backing);
    }
    let turned = turned(&backings, steps);
    for (addr, backing) in ring.iter().zip(turned) {
        if let Some(object) = ctx.dll_mut().objects.get_mut(addr)
            && let Kind::Surface(surface) = &mut object.kind
        {
            surface.backing = backing;
        }
    }
    present(ctx, core_of(ctx.dll(), this.0))?;
    Ok(Reply::Return(DD_OK))
}

/// DD_OK (Flip は即座に終わる。垂直同期を待つ実装ではない)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn get_flip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetFlipStatus";
    surface(ctx.dll(), API, this.0)?;
    // 実機: flags が 0 だと DDERR_INVALIDPARAMS、1 だと DD_OK (ddflip.golden)。
    Ok(Reply::Return(if flags.0 == 0 {
        DDERR_INVALIDPARAMS
    } else {
        DD_OK
    }))
}
