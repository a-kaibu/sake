//! IDirect3DDevice7 の Clear と、メモリの頂点の列からの DrawPrimitive 系。

use crate::win::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, surface};
use super::super::blit::{self, Rect};
use super::super::raster;
use super::super::surface::{read_surface_band, write_band};
use super::render::{parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, draw_xyz_flat_bytes, draw_xyz_primitive};
use super::{E_INVALIDARG, device7};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::{Reply, state};

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DCLEAR_TARGET・ZBUFFER・STENCIL 以外のフラグ、
///   ステンシルの消去、対応しない形式の描画先、読めない矩形なら `End`
/// - 後: フラグ 0 なら E_INVALIDARG、ZBUFFER (z の面は付かない) なら D3DERR_ZBUFFER_NOTPRESENT。
///   TARGET なら矩形の数だけ色で塗る — 数 0 は描画先の全体。矩形は面で切り詰める
///   (d3d7draw.golden) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読んだり書いたりする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn clear(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, rects, flags, color, z, _stencil): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Clear";
    const D3DCLEAR_TARGET: u32 = 1;
    const D3DCLEAR_ZBUFFER: u32 = 2;
    const D3DCLEAR_STENCIL: u32 = 4;
    const D3DERR_ZBUFFER_NOTPRESENT: u32 = 0x8876_0816;
    if flags & !(D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL) != 0 {
        return Err(unsupported(API, DdrawCase::OtherClearFlags));
    }
    if flags & D3DCLEAR_STENCIL != 0 {
        return Err(unsupported(API, DdrawCase::StencilClear));
    }
    if flags & (D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER) == 0 {
        // 実機: フラグ 0 は E_INVALIDARG (d3d7draw.golden の clear-noflags)。
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = device7(ctx.dll(), API, this)?;
    let surface_id = dev.surface;
    let zsurface_id = if flags & D3DCLEAR_ZBUFFER != 0 {
        let zsurface = surface(ctx.dll(), API, surface_id)?.zbuf;
        if zsurface.is_none() {
            return Ok(Reply::Return(D3DERR_ZBUFFER_NOTPRESENT));
        }
        zsurface
    } else {
        None
    };
    let target = surface(ctx.dll(), API, surface_id)?;
    let bounds = target.plane.bounds();
    let color_raw = if flags & D3DCLEAR_TARGET != 0 {
        Some(raster::clear_raw(target.format(), color).ok_or(unsupported(API, DdrawCase::ClearOtherTargetFormat))?)
    } else {
        None
    };
    // 深度は 0 から 1 を 65536 倍して切り捨て、両端に切り詰める
    // (実機: d3d7zbuf.golden — 0.5 は 0x8000、1.0 は 0xffff、0.0 は 0)。
    let zf = f32::from_bits(z);
    let depth_raw = if zf >= 1.0 {
        0xffff
    } else if zf > 0.0 {
        let scaled = (zf * 65536.0).to_bits();
        let fixed = raster::fixed(scaled).unwrap_or(0).checked_shr(32).unwrap_or(0);
        u32::try_from(fixed).unwrap_or(0xffff).min(0xffff)
    } else {
        0
    };
    let mut areas = Vec::new();
    if count == 0 {
        // 実機: 矩形の数 0 は描画先の全体を塗る (d3d7draw.golden の clear-zero)。
        areas.push(bounds);
    } else {
        let bytes = read_in(ctx, API, rects, count.checked_mul(16).ok_or(crate::win::state("矩形の大きさ"))?)?;
        for index in 0..usize::try_from(count).unwrap_or(usize::MAX) {
            let at = index.checked_mul(16).ok_or(crate::win::state("矩形の番号"))?;
            let mut sixteen = [0u8; 16];
            sixteen.copy_from_slice(bytes.get(at..at.checked_add(16).ok_or(crate::win::state("矩形の大きさ"))?).ok_or(crate::win::state("矩形の読み"))?);
            let rect = Rect::from_bytes(sixteen);
            let clipped = Rect {
                left: rect.left.max(bounds.left),
                top: rect.top.max(bounds.top),
                right: rect.right.min(bounds.right),
                bottom: rect.bottom.min(bounds.bottom),
            };
            if clipped.left < clipped.right && clipped.top < clipped.bottom {
                areas.push(clipped);
            }
        }
    }
    for area in areas {
        if let (Some(raw), true) = (color_raw, flags & D3DCLEAR_TARGET != 0) {
            let mut band = read_surface_band(ctx, API, surface_id, area)?;
            blit::fill(&mut band.bytes, band.plane, band.rect, raw).ok_or(crate::win::state("確かめた塗りつぶしができない"))?;
            write_band(ctx, &band)?;
        }
        if let Some(zid) = zsurface_id {
            let mut zband = read_surface_band(ctx, API, zid, area)?;
            blit::fill(&mut zband.bytes, zband.plane, zband.rect, depth_raw).ok_or(crate::win::state("確かめた深度の塗りつぶしができない"))?;
            write_band(ctx, &zband)?;
        }
    }
    Ok(Reply::Return(DD_OK))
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
///
/// # 契約
/// - 前: this は IDirect3DDevice7 のオブジェクトとして API 層で確かめられる
/// - 拒む: 0 でないフラグ、読めない頂点か索引、頂点の数を超える索引なら `End`
/// - 後: 未知の primitive の種類は何もせず DD_OK。それ以外は画面座標の頂点を描く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点か索引か帯の読み書きの途中で止まる
fn draw_tl_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, args: TlDrawArgs) -> Result<Reply, End> {
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    let TlDrawArgs { api, this, primtype, vertices, count, flags, indices } = args;
    if flags != 0 {
        return Err(unsupported(api, DdrawCase::NonzeroFlag));
    }
    let _ = device7(ctx.dll(), api, this)?;
    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        // 実機: 未知の種類 99 は何もせず DD_OK (d3d7tri.golden の draw-badtype)。
        return Ok(Reply::Return(DD_OK));
    }
    let bytes_len = count.checked_mul(32).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, api, vertices, bytes_len)?;
    let verts = parse_vertices(&bytes, count)?;
    if let Some((indices, index_count)) = indices {
        let idx_len = index_count.checked_mul(2).ok_or(state("索引の大きさ"))?;
        let idx_bytes = read_in(ctx, api, indices, idx_len)?;
        let remapped = remap_by_indices(api, &idx_bytes, index_count, &verts)?;
        return render(ctx, api, this, primtype, &remapped, None);
    }
    render(ctx, api, this, primtype, &verts, None)
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DFVF_TLVERTEX でない FVF (0 は E_FAIL を返す)、
///   0 でないフラグ、読めない頂点、主面の描画先なら `End`
/// - 後: 三角形リスト (4) とストリップ (5) は頂点を読んで描画先へ三角形を塗る — 画素の中心は整数で、
///   中か境界の上なら灯る。カリング (ステート 22) は既定の 3 なら時計回りを描かない。
///   それ以外の種類 (未知の 99 を含む) は何もせず DD_OK。頂点の数が足りなければ描ける分だけ。
///   シーンの外でも描く (d3d7tri.golden)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点か帯の読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn draw_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, vertices, count, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitive";
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    if fvf == 0 {
        device7(ctx.dll(), API, this)?;
        return Ok(Reply::Return(E_FAIL));
    }
    if fvf != D3DFVF_TLVERTEX {
        return draw_xyz_primitive(ctx, XyzDrawArgs { api: API, this, primtype, fvf, vertices, count, flags, indices: None });
    }
    draw_tl_primitive(ctx, TlDrawArgs { api: API, this, primtype, vertices, count, flags, indices: None })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、D3DFVF_TLVERTEX でない FVF (0 は E_FAIL を返す)、
///   0 でないフラグ、読めない頂点か索引、頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点で描く — 並べ替えた頂点の列の DrawPrimitive と同じ。索引の数が 3 の
///   倍数でなければ描ける分だけ。それ以外の種類 (未知の 99 を含む) は何もせず DD_OK
///   (d3d7idx.golden) @test(sake::guests d3d7idx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点か索引か帯の読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn draw_indexed_primitive(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, vertices, count, indices, index_count, flags): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitive";
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    if fvf == 0 {
        device7(ctx.dll(), API, this)?;
        return Ok(Reply::Return(E_FAIL));
    }
    let xyz = fvf != D3DFVF_TLVERTEX;
    if xyz {
        return draw_xyz_primitive(ctx, XyzDrawArgs { api: API, this, primtype, fvf, vertices, count, flags, indices: Some((indices, index_count)) });
    }
    draw_tl_primitive(ctx, TlDrawArgs { api: API, this, primtype, vertices, count, flags, indices: Some((indices, index_count)) })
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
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
    let lighting = dev.states.get(137).copied().unwrap_or(1) != 0;
    if count == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let (bytes, build_fvf) = super::strided::read_strided_vertices(ctx, api, data, count, fvf, lighting)?;
    draw_xyz_flat_bytes(ctx, super::xyz::XyzFlatArgs { api, this, primtype, fvf: build_fvf, bytes: &bytes, indices })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、0 でないフラグ、読めない構造や頂点なら `End`
/// - 後: XYZ 系の頂点を strided の配列から描く。TLVERTEX など変換済みの位置は 0x887602e1
///   (実機: d3d7dps.golden) @test(sake::guests d3d7dps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn draw_primitive_strided(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, data, count, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitiveStrided";
    draw_strided_xyz(ctx, StridedDrawArgs { api: API, this, primtype, fvf, data, count, flags, indices: None })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、0 でないフラグ、読めない構造や頂点か索引、
///   頂点の数を超える索引なら `End`
/// - 後: 索引の示す頂点で strided の配列から描く。TLVERTEX など変換済みの位置は 0x887602e1
///   (実機: d3d7dps.golden) @test(sake::guests d3d7dps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn draw_indexed_primitive_strided(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, fvf, data, count, indices, index_count, flags): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitiveStrided";
    draw_strided_xyz(ctx, StridedDrawArgs { api: API, this, primtype, fvf, data, count, flags, indices: Some((indices, index_count)) })
}
