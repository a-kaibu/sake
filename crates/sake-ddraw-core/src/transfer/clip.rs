//! 転送の矩形の切り取りと DDBLTFX の読み取り。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::surface::plane::{Plane, Rect};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::blt::needs_fx;
use crate::borrow::Surfaces;
use crate::codes::DDERR_INVALIDPARAMS;
use crate::creation::DDSCAPS_PRIMARYSURFACE;
use crate::device7::broken;
use crate::objects::{Kind, Table};
use crate::wire::{BltFx, FX_LEN, Layout as _};

/// 実機がどの組でも DDERR_INVALIDPARAMS で断る旗 (ddflags.golden)。
const REFUSED: u32 = 0x2000_0000;

/// 転送先に付けたクリッパの矩形。
pub(super) enum Clip {
    /// クリッパが無い。
    Free,
    /// 主面。クリッパのウィンドウで切るので、画面の外へ出る矩形も受ける (guest/ddclipfree.golden の beyond・outside)。
    Window,
    /// リストを決めていないクリッパ。
    Unlisted,
    /// リストの矩形。
    Listed(Vec<Rect>),
}

impl Clip {
    /// 転送先の矩形の指定 `wanted` (無ければ `bounds` の全体)。
    pub(super) fn target(&self, plane: Plane, wanted: Option<Rect>) -> Option<Rect> {
        let to = wanted.absent(Absent::Omitted, plane.bounds());
        let fits = match self {
            Clip::Listed(_) | Clip::Window => !to.is_empty(),
            Clip::Free | Clip::Unlisted => plane.contains(to),
        };
        fits.then_some(to)
    }

    /// 写してよい矩形の列。
    pub(super) fn rects(&self) -> Option<&[Rect]> {
        match self {
            Clip::Free | Clip::Window | Clip::Unlisted => None,
            Clip::Listed(rects) => Some(rects),
        }
    }
}

/// 面 `this` に付けたクリッパの矩形。
pub(super) fn clip_of(table: &Table, this: u32) -> Result<Clip, Halt> {
    let surface = table.surface(this)?;
    if surface.is(DDSCAPS_PRIMARYSURFACE) && surface.backing.is_none() {
        return Ok(Clip::Window);
    }
    let Some(clipper) = surface.clipper else { return Ok(Clip::Free) };
    let Kind::Clipper(clipper) = table.kind(clipper)? else { return Err(broken("面のクリッパが無い")) };
    Ok(clipper.list.as_ref().map(|list| Clip::Listed(list.rects.clone())).absent(Absent::Unset, Clip::Unlisted))
}

/// Blt の旗を見る前の DDBLTFX の誤りを確かめ、DDBLTFX を読む。
///
/// # 契約
/// - 拒む: 読めない番地は扱わない使い方。`REFUSED` の旗、NULL でない違う大きさの DDBLTFX、DDBLTFX の要る旗 ([`needs_fx`]) に NULL は DDERR_INVALIDPARAMS
/// - 後: 番地の DDBLTFX。NULL なら全ての欄が 0 @test(sake::guests ddmix::the_default_host_matches_windows)
pub(super) fn read_fx(state: &mut Surfaces<'_>, flags: u32, fx: Va) -> Result<Result<BltFx, u32>, Halt> {
    if flags & REFUSED != 0 {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    if fx.get() == 0 {
        return Ok(if needs_fx(flags) { Err(DDERR_INVALIDPARAMS) } else { Ok(BltFx::default()) });
    }
    if state.word(fx)? != FX_LEN {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    let length = usize::try_from(FX_LEN).map_err(|_| broken("構造体の長さ"))?;
    Ok(Ok(BltFx::read(&state.read(fx, length)?).ok_or(broken("構造体の長さ"))?))
}
