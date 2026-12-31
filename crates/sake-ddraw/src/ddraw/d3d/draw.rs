//! IDirect3DDevice7 の Clear と、メモリの頂点の列からの DrawPrimitive 系。

use sake_ddraw_core::buffers::Run;
use sake_ddraw_core::vertices::vertices;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in};
use sake_ddraw_core::figures::{Asked, Figures, Reading};
use super::render::{Drawing, parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, XyzFlatArgs, draw_xyz_flat_bytes, draw_xyz_primitive};
use super::{any_device7, device7};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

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
