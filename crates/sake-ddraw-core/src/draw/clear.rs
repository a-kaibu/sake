//! IDirect3DDevice7 の Clear と、IDirect3DViewport3 の Clear・Clear2。

use sake_raster::geom::Point;
use sake_raster::soft3d::output::clear_raw;
use sake_raster::surface::blit::{self, Masked, Source, Transfer};
use sake_raster::surface::plane::{Format, Rect};
use sake_winapi::args::{Color, ComObject, DataLength, Flags, Number, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::depths::{drawn_depth, hal_depth};
use super::{Painting, Shown};
use crate::borrow::Surfaces;
use crate::buffers::Run;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_STENCILBUFFER_NOTPRESENT, D3DERR_VIEWPORTDATANOTSET, D3DERR_VIEWPORTHASNODEVICE, D3DERR_ZBUFFER_NOTPRESENT, DD_OK, E_INVALIDARG};
use crate::creation::DDPF_STENCILBUFFER;
use crate::device7::broken;
use crate::objects::Kind;
use crate::view::{clearable, material_fill};

#[cfg(test)]
mod tests;

const D3DCLEAR_TARGET: u32 = 1;
const D3DCLEAR_ZBUFFER: u32 = 2;
const D3DCLEAR_STENCIL: u32 = 4;

/// Clear の引数。
#[derive(Clone, Copy)]
struct Clearing {
    count: DataLength,
    rects: Va,
    flags: u32,
    color: u32,
    z: u32,
    stencil: u32,
}

/// 塗る矩形。数 0 は `bounds` の全体、ほかは渡された矩形を `bounds` で切り詰めたもの (空の矩形は除く)。
fn areas(state: &mut Surfaces<'_>, (count, rects): (DataLength, Va), bounds: Rect) -> Result<Vec<Rect>, Halt> {
    let mut areas = Vec::new();
    if count.0 == 0 {
        // 実機: 矩形の数 0 は描画先の全体を塗る (d3d7draw.golden の clear-zero)。
        if bounds.left < bounds.right && bounds.top < bounds.bottom {
            areas.push(bounds);
        }
        return Ok(areas);
    }
    let length = Run { count: count.0, stride: 16 }.bytes().and_then(|length| usize::try_from(length).ok()).ok_or(broken("矩形の大きさ"))?;
    let bytes = state.read(rects, length)?;
    areas.extend(bytes.as_chunks::<16>().0.iter().filter_map(|sixteen| Rect::from_bytes(*sixteen).overlap(bounds)));
    Ok(areas)
}

/// 装置 `this` を消去する。
fn device(state: &mut Surfaces<'_>, this: u32, clearing: Clearing, shown: &mut Shown) -> Result<u32, Halt> {
    let Clearing { count, rects, flags, color, z, stencil } = clearing;
    if flags & !(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL) != 0 {
        return Err(Halt::Refused(DdrawCase::OtherClearFlags.into()));
    }
    if flags == 0 {
        // 実機: フラグ 0 は E_INVALIDARG (d3d7draw.golden の clear-noflags)。
        return Ok(E_INVALIDARG);
    }
    let dev = state.table.measured7(this)?;
    let (surface_id, software, view) = (dev.surface, dev.rasterizer.draws_in_software(), dev.view_rect());
    let z = (flags & D3DCLEAR_ZBUFFER != 0).then(|| f32::from_bits(z));
    let stencil = (flags & D3DCLEAR_STENCIL != 0).then(|| {
        let [low, ..] = stencil.to_le_bytes();
        low
    });
    let depth = if z.is_some() || stencil.is_some() {
        let Some(depth) = state.table.surface(surface_id)?.zbuf() else { return Ok(D3DERR_ZBUFFER_NOTPRESENT) };
        let zsurface = state.table.surface(depth)?;
        if stencil.is_some() && zsurface.described.flags & DDPF_STENCILBUFFER == 0 {
            return Ok(D3DERR_STENCILBUFFER_NOTPRESENT);
        }
        let with = if software {
            drawn_depth(zsurface)?.clearing(z, stencil)
        } else {
            hal_depth(zsurface).ok_or(Halt::Refused(DdrawCase::HardwareDevice.into()))?.clearing(z, stencil)
        };
        Some((depth, with, "確かめた深度の塗りつぶしができない"))
    } else {
        None
    };
    let target = state.table.surface(surface_id)?;
    // 塗るのはビューポートの中だけ (kikizake D3D7.CLEAR)。
    let whole = target.plane.bounds();
    let bounds = Rect { left: whole.left.max(view.left), top: whole.top.max(view.top), right: whole.right.min(view.right), bottom: whole.bottom.min(view.bottom) };
    let painted = if flags & D3DCLEAR_TARGET != 0 {
        // 実機: HAL の装置の Clear は、32 ビットの描画先の上の 8 ビットも色のまま書く (d3d7haltri.golden の blend の背景)。
        let raw = match (software, target.format()) {
            (true, format) => clear_raw(format, color).ok_or(Halt::Refused(DdrawCase::ClearOtherTargetFormat.into()))?,
            (false, Format::Rgb32) => color,
            (false, _) => return Err(Halt::Refused(DdrawCase::HardwareDevice.into())),
        };
        Some((surface_id, Masked { value: raw, mask: u32::MAX }, "確かめた塗りつぶしができない"))
    } else {
        None
    };
    for area in areas(state, (count, rects), bounds)? {
        for (id, with, message) in [painted, depth].into_iter().flatten() {
            let mut band = Shown::read(state, id, area)?;
            blit::fill_masked(&mut band.bytes, band.plane, band.rect, with).ok_or(broken(message))?;
            shown.write(state, &band)?;
        }
    }
    Ok(DD_OK)
}

/// IDirect3DDevice7::Clear。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DCLEAR_TARGET・ZBUFFER・STENCIL 以外のフラグ、
///   対応しない形式の描画先、読めない矩形は扱わない使い方
/// - 後: フラグ 0 なら E_INVALIDARG、ZBUFFER か STENCIL で z の面が無いなら D3DERR_ZBUFFER_NOTPRESENT、STENCIL で z の面にステンシルが
///   無いなら D3DERR_STENCILBUFFER_NOTPRESENT で何も塗らない (ddzdraw.golden の refused) @test(sake::guests ddzdraw::the_default_host_matches_windows)
///   TARGET なら矩形の数だけ色で塗る — 数 0 はビューポートの全体。矩形は面とビューポートで切り詰める
///   (d3d7draw.golden) @test(ddraw_clear_checks_flags_first) @test(sake::guests d3d7draw::the_default_host_matches_windows)
pub struct DeviceClear;

impl Painting for DeviceClear {
    type Args = (ComObject, DataLength, Va, Flags, Color, SingleBits, Number);

    fn paint(state: &mut Surfaces<'_>, (this, count, rects, flags, color, z, stencil): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        device(state, this.0, Clearing { count, rects, flags: flags.0, color: color.0, z: z.0, stencil: stencil.0 }, shown)
    }
}

/// 消去するビューポートの行き先。
enum Aim {
    /// 装置の番地と、背景の色。
    At { device: u32, color: u32 },
    /// 消去できない時の答え。
    Refused(u32),
}

/// 消去するビューポート `this` の装置に、視野を写す。装置に付いていなければ D3DERR_VIEWPORTHASNODEVICE、視野が決まっていなければ
/// D3DERR_VIEWPORTDATANOTSET (guest/d3d6odd.golden の clear lone と clear unset)。
fn aimed(state: &mut Surfaces<'_>, this: u32) -> Result<Aim, Halt> {
    let view = state.table.viewport(this)?;
    let Some(at) = view.device else { return Ok(Aim::Refused(D3DERR_VIEWPORTHASNODEVICE)) };
    let Some(window) = view.window else { return Ok(Aim::Refused(D3DERR_VIEWPORTDATANOTSET)) };
    let color = match view.background.and_then(|handle| state.table.objects.get(&handle)).map(|object| &object.kind) {
        Some(Kind::Material(material)) => material_fill(&material.words),
        Some(_) | None => 0,
    };
    let [x, y, width, height] = window.area;
    state.table.any_device7_mut(at)?.viewport = [x, y, width, height, 0, 0x3f80_0000];
    Ok(Aim::At { device: at, color })
}

/// 深度の面 `target` の、ビューポートの範囲 `view` に、背景の深度面 `face` の全体を引き伸ばして写す。`areas` の外は変えない
/// (guest/d3d6part.golden の part)。
fn paint_backdrop(state: &mut Surfaces<'_>, (face, target): (u32, u32), view: Rect, areas: &[Rect], shown: &mut Shown) -> Result<(), Halt> {
    let from = state.table.core_of(face);
    let whole = state.table.surface(from)?.plane.bounds();
    let source = Shown::read(state, from, whole)?;
    let target_bounds = state.table.surface(target)?.plane.bounds();
    let Some(rows) = view.overlap(target_bounds) else { return Ok(()) };
    let mut band = Shown::read(state, target, rows)?;
    if source.plane.format().bytes() != band.plane.format().bytes() {
        return Err(Halt::Refused(DdrawCase::BackgroundDepthFormat.into()));
    }
    blit::stretch(&mut band.bytes, band.plane, Point { x: 0, y: rows.top }, Source { bytes: &source.bytes, plane: source.plane, lead: [0; 3] }, Transfer::plain(whole, view), Some(areas)).ok_or(broken("確かめた背景の深度の写しができない"))?;
    shown.write(state, &band)
}

/// IDirect3DViewport3::Clear。描画先は背景の材料の拡散の色 (無ければ黒) で、深度は 1 で塗る。深度の面が無ければ、深度の旗は無いのと同じ
/// (guest/d3d6draw.golden の clear)。
///
/// # 契約
/// - 後: 装置の無いビューポートは D3DERR_VIEWPORTHASNODEVICE、視野の無いものは D3DERR_VIEWPORTDATANOTSET @test(ddraw_clear_checks_flags_first) @test(sake::guests d3d6odd::the_default_host_matches_windows)
pub struct ViewportClear;

impl Painting for ViewportClear {
    type Args = (ComObject, DataLength, Va, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, count, rects, flags): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        let (device_at, color) = match aimed(state, this.0)? {
            Aim::At { device, color } => (device, color),
            Aim::Refused(answer) => return Ok(answer),
        };
        // 描画先も深度も指さない旗は E_INVALIDARG (guest/d3d6odd.golden の clear)。
        if flags.0.trailing_zeros() >= 2 {
            return Ok(E_INVALIDARG);
        }
        if flags.0 > 3 {
            return Err(Halt::Refused(DdrawCase::OtherClearFlags.into()));
        }
        let target = state.table.any_device7(device_at)?.surface;
        let zbuffer = state.table.surface(target)?.zbuf();
        let flags = clearable(flags.0, zbuffer.is_some());
        if count.0 == 0 || flags == 0 {
            return Ok(DD_OK);
        }
        // 背景の深度面があれば、深度は 1 でなく背景の深度面で塗る。
        let backdrop = state.table.viewport(this.0)?.depth.filter(|_| flags & 2 != 0);
        if backdrop.is_some_and(|backdrop| !backdrop.readable(state.table)) {
            return Ok(E_INVALIDARG);
        }
        let answer = device(state, device_at, Clearing { count, rects, flags, color, z: 0x3f80_0000, stencil: 0 }, shown)?;
        if let (Some(backdrop), Some(zbuffer)) = (backdrop, zbuffer) {
            let view = state.table.any_device7(device_at)?.view_rect();
            let areas = areas(state, (count, rects), view)?;
            paint_backdrop(state, (backdrop.face, zbuffer), view, &areas, shown)?;
        }
        Ok(answer)
    }
}

/// IDirect3DViewport3::Clear2。深度の面が無いのに深度の旗があれば D3DERR_ZBUFFER_NOTPRESENT で、描画先も塗らない。
pub struct ViewportClear2;

impl Painting for ViewportClear2 {
    type Args = (ComObject, DataLength, Va, Flags, Color, SingleBits, Number);

    fn paint(state: &mut Surfaces<'_>, (this, count, rects, flags, color, z, stencil): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        let device_at = match aimed(state, this.0)? {
            Aim::At { device, .. } => device,
            Aim::Refused(answer) => return Ok(answer),
        };
        if count.0 == 0 {
            return Ok(DD_OK);
        }
        // 背景の深度面を据えたビューポートの深度の Clear2 は E_INVALIDARG (guest/d3d6part.golden の clear2)。
        if flags.0 & 2 != 0 && state.table.viewport(this.0)?.depth.is_some() {
            return Ok(E_INVALIDARG);
        }
        let target = state.table.any_device7(device_at)?.surface;
        // 深度の面の無い描画先へのステンシルは Z バッファが無いと答え、描画先と一緒の知らない旗 8 は無視する (guest/d3d6odd.golden の clear2)。
        if flags.0 == 4 && state.table.surface(target)?.zbuf().is_none() {
            return Ok(D3DERR_ZBUFFER_NOTPRESENT);
        }
        let flags = if flags.0 == 9 { 1 } else { flags.0 };
        device(state, device_at, Clearing { count, rects, flags, color: color.0, z: z.0, stencil: stencil.0 }, shown)
    }
}
