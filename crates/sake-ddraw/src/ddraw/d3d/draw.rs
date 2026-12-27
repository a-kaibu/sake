//! IDirect3DDevice7 の Clear と、メモリの頂点の列からの DrawPrimitive 系。

use sake_ddraw_core::buffers::Run;
use sake_ddraw_core::vertices::vertices;
use sake::guest::Va;
use sake::win::args::{Color, ComObject, DataLength, Flags, Number, SingleBits, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, surface};
use sake_raster::soft3d::output::clear_raw;
use sake_raster::surface::blit::{self, Masked};
use sake_raster::surface::plane::{Format, Rect};
use super::super::transfer::{read_surface_band, write_band};
use sake_ddraw_core::figures::{Asked, Figures, Reading};
use sake_ddraw_core::creation::DDPF_STENCILBUFFER;
use super::render::{Drawing, drawn_depth, hal_depth, parse_vertices, remap_by_indices, render, viewport_of};
use super::xyz::{XyzDrawArgs, XyzFlatArgs, draw_xyz_flat_bytes, draw_xyz_primitive};
use super::{E_INVALIDARG, any_device7, device7, measured7};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DCLEAR_TARGET・ZBUFFER・STENCIL 以外のフラグ、
///   対応しない形式の描画先、読めない矩形なら `End`
/// - 後: フラグ 0 なら E_INVALIDARG、ZBUFFER か STENCIL で z の面が無いなら D3DERR_ZBUFFER_NOTPRESENT、STENCIL で z の面にステンシルが
///   無いなら D3DERR_STENCILBUFFER_NOTPRESENT で何も塗らない (ddzdraw.golden の refused) @test(sake::guests ddzdraw::the_default_host_matches_windows)
///   TARGET なら矩形の数だけ色で塗る — 数 0 はビューポートの全体。矩形は面とビューポートで切り詰める
///   (d3d7draw.golden) @test(sake::guests d3d7draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn clear(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, rects, flags, color, z, stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Clear";
    const D3DCLEAR_TARGET: u32 = 1;
    const D3DCLEAR_ZBUFFER: u32 = 2;
    const D3DCLEAR_STENCIL: u32 = 4;
    const D3DERR_ZBUFFER_NOTPRESENT: u32 = 0x8876_0816;
    const D3DERR_STENCILBUFFER_NOTPRESENT: u32 = 0x8876_0817;
    if flags.0 & !(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL) != 0 {
        return Err(unsupported(API, DdrawCase::OtherClearFlags));
    }
    if flags.0 == 0 {
        // 実機: フラグ 0 は E_INVALIDARG (d3d7draw.golden の clear-noflags)。
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = measured7(ctx.dll(), API, this.0)?;
    let (surface_id, software) = (dev.surface, dev.rasterizer.draws_in_software());
    let z = (flags.0 & D3DCLEAR_ZBUFFER != 0).then(|| f32::from_bits(z.0));
    let stencil = (flags.0 & D3DCLEAR_STENCIL != 0).then(|| {
        let [low, ..] = stencil.0.to_le_bytes();
        low
    });
    let depth = if z.is_some() || stencil.is_some() {
        let Some(depth) = surface(ctx.dll(), API, surface_id)?.zbuf() else { return Ok(Reply::Return(D3DERR_ZBUFFER_NOTPRESENT)) };
        let zsurface = surface(ctx.dll(), API, depth)?;
        if stencil.is_some() && zsurface.described.flags & DDPF_STENCILBUFFER == 0 {
            return Ok(Reply::Return(D3DERR_STENCILBUFFER_NOTPRESENT));
        }
        let with = if software {
            drawn_depth(zsurface, API)?.clearing(z, stencil)
        } else {
            hal_depth(zsurface).ok_or(unsupported(API, DdrawCase::HardwareDevice))?.clearing(z, stencil)
        };
        Some((depth, with, "確かめた深度の塗りつぶしができない"))
    } else {
        None
    };
    let target = surface(ctx.dll(), API, surface_id)?;
    // 塗るのはビューポートの中だけ (kikizake D3D7.CLEAR)。
    let whole = target.plane.bounds();
    let view = viewport_of(dev.viewport);
    let bounds = Rect { left: whole.left.max(view.left), top: whole.top.max(view.top), right: whole.right.min(view.right), bottom: whole.bottom.min(view.bottom) };
    let color_raw = if flags.0 & D3DCLEAR_TARGET != 0 {
        // 実機: HAL の装置の Clear は、32 ビットの描画先の上の 8 ビットも色のまま書く (d3d7haltri.golden の blend の背景)。
        match (software, target.format()) {
            (true, format) => Some(clear_raw(format, color.0).ok_or(unsupported(API, DdrawCase::ClearOtherTargetFormat))?),
            (false, Format::Rgb32) => Some(color.0),
            (false, _) => return Err(unsupported(API, DdrawCase::HardwareDevice)),
        }
    } else {
        None
    };
    let areas = cleared_areas(ctx, API, (count, rects), bounds)?;
    let target = color_raw.filter(|_| flags.0 & D3DCLEAR_TARGET != 0).map(|raw| (surface_id, Masked { value: raw, mask: u32::MAX }, "確かめた塗りつぶしができない"));
    for area in areas {
        for (id, with, broken) in [target, depth].into_iter().flatten() {
            let mut band = read_surface_band(ctx, API, id, area)?;
            blit::fill_masked(&mut band.bytes, band.plane, band.rect, with).ok_or(sake::win::state(broken))?;
            write_band(ctx, &band)?;
        }
    }
    Ok(Reply::Return(DD_OK))
}




/// Clear の塗る矩形。数 0 は `bounds` の全体、ほかは渡された矩形を `bounds` で切り詰めたもの (空の矩形は除く)。
pub(super) fn cleared_areas(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (count, rects): (DataLength, Va), bounds: Rect) -> Result<Vec<Rect>, End> {
    let mut areas = Vec::new();
    if count.0 == 0 {
        // 実機: 矩形の数 0 は描画先の全体を塗る (d3d7draw.golden の clear-zero)。
        if bounds.left < bounds.right && bounds.top < bounds.bottom {
            areas.push(bounds);
        }
        return Ok(areas);
    }
    let bytes = read_in(ctx, api, rects.get(), Run { count: count.0, stride: 16 }.bytes().ok_or(state("矩形の大きさ"))?)?;
    areas.extend(bytes.as_chunks::<16>().0.iter().filter_map(|sixteen| Rect::from_bytes(*sixteen).overlap(bounds)));
    Ok(areas)
}

/// TLVERTEX の描画の引数の束 — メモリの頂点と、索引描画なら索引の場所と数。
struct TlDrawArgs {
    api: &'static str,
    this: u32,
    primtype: u32,
    vertices: u32,
    count: u32,
    flags: u32,
    indices: Option<(u32, u32)>,
}

/// TLVERTEX の頂点を読み、必要なら索引で並べ替えて描く —
/// DrawPrimitive と DrawIndexedPrimitive で共有。
fn draw_tl_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, args: TlDrawArgs) -> Result<Reply, End> {
    let TlDrawArgs { api, this, primtype, vertices, count, flags, indices } = args;
    if flags != 0 {
        return Err(unsupported(api, DdrawCase::NonzeroFlag));
    }
    let _ = device7(ctx.dll(), api, this)?;
    let Some(Reading { topology, count: _, used, indices }) = Reading::of(Asked { kind: primtype, count }, indices) else {
        // 実機: 未知の種類 99 は何もせず DD_OK (d3d7tri.golden の draw-badtype)。
        return Ok(Reply::Return(DD_OK));
    };
    let bytes_len = Run { count: used, stride: 32 }.bytes().ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, api, vertices, bytes_len)?;
    let (verts, loose) = remap_by_indices(ctx, api, indices, parse_vertices(&bytes, used)?)?;
    render(ctx, api, this, Drawing::Screen(Figures::of(topology, &verts), None, loose))
}

/// ゲストのメモリから読んだのでない頂点の並び `bytes` (Direct3D 5・6 の Begin と End の間に集めたもの) を描く。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, (u32, u32, u32), (&[u8], &[u8])) -> Result<Reply, End>)]
pub(super) fn draw_bytes(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, (primtype, fvf, count): (u32, u32, u32), (bytes, unused): (&[u8], &[u8])) -> Result<Reply, End> {
    let Some(reading) = Reading::of(Asked { kind: primtype, count }, None) else { return Ok(Reply::Return(DD_OK)) };
    if fvf & 0x0e == 0x04 {
        let verts = parse_vertices(bytes, reading.used)?;
        let loose = vertices(unused, unused.as_chunks::<32>().0.len()).ok_or(state("頂点の読み"))?;
        return render(ctx, api, this, Drawing::Screen(Figures::of(reading.topology, &verts), None, loose));
    }
    draw_xyz_flat_bytes(ctx, XyzFlatArgs { api, this, reading, fvf, bytes, unused })
}

/// 頂点の形 (FVF) で、画面座標の頂点と XYZ 系の頂点の描画に分ける。形が 0 なら E_FAIL。DrawPrimitive と DrawIndexedPrimitive で共有。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, XyzDrawArgs) -> Result<Reply, End>)]
fn draw_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzDrawArgs) -> Result<Reply, End> {
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    let XyzDrawArgs { api, this, primtype, fvf, vertices, count, flags, indices } = args;
    match fvf {
        0 => {
            device7(ctx.dll(), api, this)?;
            Ok(Reply::Return(E_FAIL))
        }
        D3DFVF_TLVERTEX if any_device7(ctx.dll(), api, this)?.rasterizer.draws_in_software() => draw_tl_primitive(ctx, TlDrawArgs { api, this, primtype, vertices, count, flags, indices }),
        _ => draw_xyz_primitive(ctx, args),
    }
}

/// 三角形リスト (4) とストリップ (5) は頂点を読んで描画先へ三角形を塗る — 画素の中心は整数で、。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, vertices, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitive";
    draw_vertices(ctx, XyzDrawArgs { api: API, this: this.0, primtype: primtype.0, fvf: fvf.0, vertices: vertices.get(), count: count.0, flags: flags.0, indices: None })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DFVF_TLVERTEX でない FVF (0 は E_FAIL を返す)、
///   0 でないフラグ、読めない頂点か索引、頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点で描く — 並べ替えた頂点の列の DrawPrimitive と同じ。索引の数が 3 の
///   倍数でなければ描ける分だけ。それ以外の種類 (未知の 99 を含む) は何もせず DD_OK
///   (d3d7idx.golden) @test(sake::guests d3d7idx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_indexed_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, vertices, count, indices, index_count, flags): (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitive";
    draw_vertices(ctx, XyzDrawArgs { api: API, this: this.0, primtype: primtype.0, fvf: fvf.0, vertices: vertices.get(), count: count.0, flags: flags.0, indices: Some((indices.get(), index_count.0)) })
}

/// strided の描画に渡す引数の束。
struct StridedDrawArgs {
    api: &'static str,
    this: u32,
    primtype: u32,
    fvf: u32,
    data: u32,
    count: u32,
    flags: u32,
    indices: Option<(u32, u32)>,
}

/// strided の XYZ 頂点を平らにして描く — DrawPrimitiveStrided と indexed で共有。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、0 でないフラグ、読めない構造や頂点か索引なら `End`
/// - 後: 位置が XYZ でなければ 0x887602e1。XYZ なら配列を stride にしたがって読み、平らな頂点の
///   描画と同じく変換して描く。ライティングが切れていれば法線の配列は読まない
///   (実機: d3d7dps.golden) @test(sake::guests d3d7dps::the_default_host_matches_windows)
fn draw_strided_xyz(ctx: &mut Ctx<'_, '_, Ddraw>, args: StridedDrawArgs) -> Result<Reply, End> {
    let StridedDrawArgs { api, this, primtype, fvf, data, count, flags, indices } = args;
    const D3DERR_INVALIDVERTEXTYPE: u32 = 0x8876_02e1;
    if flags != 0 {
        return Err(unsupported(api, DdrawCase::NonzeroFlag));
    }
    let dev = device7(ctx.dll(), api, this)?;
    if fvf & 0x0e != 0x02 {
        // 実機: TLVERTEX (XYZRHW) は変換済みなので strided では受けず、primitive の種類・
        // シーン・頂点の数より先に 0x887602e1 (d3d7dps.golden の dps/dps-zero)。
        return Ok(Reply::Return(D3DERR_INVALIDVERTEXTYPE));
    }
    let lighting = dev.states[137] != 0;
    if count == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let Some(reading) = Reading::of(Asked { kind: primtype, count }, indices) else { return Ok(Reply::Return(DD_OK)) };
    let (bytes, build_fvf) = super::strided::read_strided_vertices(ctx, api, data, count, fvf, lighting)?;
    draw_xyz_flat_bytes(ctx, super::xyz::XyzFlatArgs { api, this, reading, fvf: build_fvf, bytes: &bytes, unused: &[] })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、0 でないフラグ、読めない構造や頂点なら `End`
/// - 後: XYZ 系の頂点を strided の配列から描く。TLVERTEX など変換済みの位置は 0x887602e1
///   (実機: d3d7dps.golden) @test(sake::guests d3d7dps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_primitive_strided(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, data, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitiveStrided";
    draw_strided_xyz(ctx, StridedDrawArgs { api: API, this: this.0, primtype: primtype.0, fvf: fvf.0, data: data.get(), count: count.0, flags: flags.0, indices: None })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、0 でないフラグ、読めない構造や頂点か索引、
///   頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点で strided の配列から描く。TLVERTEX など変換済みの位置は 0x887602e1
///   (実機: d3d7dps.golden) @test(sake::guests d3d7dps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_indexed_primitive_strided(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, data, count, indices, index_count, flags): (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitiveStrided";
    draw_strided_xyz(ctx, StridedDrawArgs { api: API, this: this.0, primtype: primtype.0, fvf: fvf.0, data: data.get(), count: count.0, flags: flags.0, indices: Some((indices.get(), index_count.0)) })
}
