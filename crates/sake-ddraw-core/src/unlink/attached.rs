//! AddAttachedSurface と DeleteAttachedSurface (実機: guest/ddattach.golden)。
//!
//! 同じ種類の面 (どちらもテクスチャか、どちらもテクスチャでなく、深度も同じ) を付けると、二つの面は輪になる: 付けられた面も、付けた面を付いている面として返す。
//! 輪の最後のつなぎ ([`Link::counted`] が偽) だけは参照を持たない。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::step::{Answer, Halt};

use super::{Unlink, Unlinking};
use crate::attach::{Link, Role, Shape};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_INVALIDPARAMS, E_INVALIDARG};
use crate::creation::{DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER};
use crate::faces::SurfaceVersion;
use crate::objects::Table;
use crate::release::Free;
use crate::planes::Chain;
use crate::surface::Surface;

const DDERR_CANNOTATTACHSURFACE: u32 = 0x8876_000A;
const DDERR_CANNOTDETACHSURFACE: u32 = 0x8876_0014;
const DDERR_SURFACEALREADYATTACHED: u32 = 0x8876_019A;
const DDERR_SURFACENOTATTACHED: u32 = 0x8876_01CC;

/// 面の種類と大きさ。
const fn shape_of(surface: &Surface) -> Shape {
    Shape { texture: surface.is(DDSCAPS_TEXTURE), depth: surface.is(DDSCAPS_ZBUFFER), size: sake_raster::geom::Size { width: surface.plane.width(), height: surface.plane.height() } }
}

/// 面 `held` を面 `this` に付けるときの間柄か、付けられないときのエラー。
///
/// # 契約
/// - 拒む: 面でなければ扱わない使い方。別の DirectDraw の面の組、輪に入っている面や連鎖・ミップマップの面を付ける輪、深度でない違う種類のビデオメモリとシステムメモリの組、IDirectDrawSurface7 より前の版の二つ目の深度も同じ
/// - 後: もう付いている面なら DDERR_SURFACEALREADYATTACHED。自分自身、[`Shape::takes`] で付けられない組、IDirectDrawSurface7 の二つ目の深度、システムメモリの面へのビデオメモリの深度は DDERR_CANNOTATTACHSURFACE。ほかは間柄 @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests dddepth::the_default_host_matches_windows)
fn joining(table: &Table, this: u32, held: u32) -> Result<Result<Role, u32>, Halt> {
    let (onto, other) = (table.surface(this)?, table.surface(held)?);
    let at = table.core_of(held);
    for link in onto.links.all() {
        if table.core_of(link.to) == at {
            return Ok(Err(DDERR_SURFACEALREADYATTACHED));
        }
    }
    let version = table.surface_version(this)?;
    if at == table.core_of(this) || !shape_of(onto).takes(shape_of(other), version) {
        return Ok(Err(DDERR_CANNOTATTACHSURFACE));
    }
    let role = shape_of(onto).role(shape_of(other));
    let (above, below) = (onto.is(DDSCAPS_VIDEOMEMORY), other.is(DDSCAPS_VIDEOMEMORY));
    let unmeasured = match role {
        Role::Ring => above != below || other.links.latest(Role::Ring).is_some() || !matches!((&onto.chain, &other.chain), (Chain::None, Chain::None)),
        Role::Depth => {
            let second = onto.zbuf().is_some();
            if (below && !above) || (second && version == SurfaceVersion::Seventh) {
                return Ok(Err(DDERR_CANNOTATTACHSURFACE));
            }
            second
        }
        Role::Apart => above != below,
    };
    if unmeasured || table.core_of(onto.owner.face) != table.core_of(other.owner.face) {
        return Err(Halt::Refused(DdrawCase::OtherAttachment.into()));
    }
    Ok(Ok(role))
}

/// AddAttachedSurface。渡された版の番地を付けて、その参照を一つ増やす。輪になるなら、付けた面は `this` の次だった面 (無ければ `this`) を次の面にする。
///
/// # Errors
///
/// 面でないか、[`joining`] の扱わない使い方。参照の数があふれれば上限。
///
/// # 契約
/// - 後: NULL は DDERR_INVALIDPARAMS、付けられない面は [`joining`] のエラー @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
pub fn add_attached_surface(state: Surfaces<'_>, (this, attached): (ComObject, ComObject)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    if attached.0 == 0 {
        return Ok(Answer::new(DDERR_INVALIDPARAMS));
    }
    let role = match joining(state.table, this.0, attached.0)? {
        Ok(role) => role,
        Err(error) => return Ok(Answer::new(error)),
    };
    state.table.retain(attached, 1)?;
    let onto = &mut state.table.surface_mut(this.0)?.links;
    let before = onto.latest(Role::Ring);
    if role == Role::Ring && let Some(next) = before {
        onto.part(next.to);
    }
    onto.join(Link { to: attached.0, counted: true, role });
    if role == Role::Ring {
        let next = before.absent(Absent::NotFound, Link { to: this.0, counted: false, role });
        state.table.surface_mut(attached.0)?.links.join(next);
    }
    Ok(Answer::new(DD_OK))
}

/// DeleteAttachedSurface。
///
/// # 契約
/// - 拒む: 面でなければ扱わない使い方。参照の無いつなぎを名指しで外すか、ほかの付いた面と一緒に外すのも同じ
/// - 後: 0 でない旗は E_INVALIDARG。NULL なら付けた面を (無くても) 全て外して DD_OK で、輪で付けられただけの面なら DDERR_CANNOTDETACHSURFACE。付けたのと同じ番地 (版も同じ) なら外して DD_OK、違えば何もせず DDERR_SURFACENOTATTACHED。外した面の参照を一つ手放す @test(sake::guests ddattach::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
pub struct Detach;

impl Unlinking for Detach {
    type Args = (ComObject, Flags, ComObject);

    fn unlink(state: Surfaces<'_>, (this, flags, attached): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        let links = state.table.surface(this.0)?.links.all().to_vec();
        if flags.0 != 0 {
            return Ok(E_INVALIDARG);
        }
        if links.iter().any(|link| !link.counted && (attached.0 == 0 || link.to == attached.0)) {
            if attached.0 == 0 && links.len() == 1 {
                return Ok(DDERR_CANNOTDETACHSURFACE);
            }
            return Err(Halt::Refused(DdrawCase::OtherAttachment.into()));
        }
        if attached.0 != 0 && links.iter().all(|link| link.to != attached.0) {
            return Ok(DDERR_SURFACENOTATTACHED);
        }
        for link in links {
            if attached.0 == 0 || link.to == attached.0 {
                state.table.unhook(this, link, freed)?;
            }
        }
        Ok(DD_OK)
    }
}

/// DeleteAttachedSurface の行。
pub type DeleteAttachedSurface = Unlink<Detach>;

#[cfg(test)]
mod tests;
