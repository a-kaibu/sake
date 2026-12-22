//! IDirect3DDevice8::ProcessVertices: 流れ 0 の頂点を変換して、頂点バッファへ書く。

use super::draw::{read, stream};
use super::pipeline::process;
use super::state::Key;
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::fixed3d::Layout;

/// D3DPV_DONOTCOPYDATA。
const BARE: u32 = 1;

/// 頂点のバイト `bytes` の語。
///
/// # 契約
/// - 後: 小さい桁からの 4 バイトずつの語 @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(&[u8]) -> Vec<u32>)]
fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

/// IDirect3DDevice8::ProcessVertices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、頂点シェーダー、測っていない頂点の形か状態、流れか行き先のバッファの外の頂点なら `End`
/// - 後: 流れ 0 の `from` 番からの `count` 個を変換して、`into` の `to` 番から書いて D3D_OK。行き先が変換した位置を持たないか、元の座標の組を持てなければ何も書かずに INVALIDCALL @test(sake::guests d3d8process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn process_vertices(ctx: &mut Ctx<'_, '_, D3d8>, (this, from, to, count, into, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ProcessVertices";
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    let device = ctx.dll().device(API, this)?;
    let shader = device.state.word(Key::VertexShader, 0);
    if shader & 1 != 0 {
        return Err(unsupported(API, D3d8Case::DrawShader));
    }
    let buffer = ctx.dll().buffer(API, into)?;
    let (base, length) = (buffer.base.get(), buffer.length);
    let (Some(layout), Some(wanted)) = (Layout::of(shader), Layout::of(buffer.form)) else {
        return Err(outside());
    };
    if !wanted.takes(layout) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let made = process(&device.state, layout).ok_or(unsupported(API, D3d8Case::DrawState))?;
    let source = stream(ctx.dll(), API, this)?;
    // 並びの中の `count` 個の頂点の、先頭からのバイトの位置と長さ。
    let span = |first: u32, stride: u32, size: u32, length: u32| {
        let skip = first.checked_mul(stride)?;
        let len = count.checked_sub(1).map_or(Some(0), |more| more.checked_mul(stride)?.checked_add(size))?;
        (skip.checked_add(len)? <= length).then_some((skip, len))
    };
    let (skip, len) = span(from, source.stride, layout.bytes(), source.length.unwrap_or(u32::MAX)).ok_or_else(outside)?;
    let vertices = read(ctx, API, source.base.wrapping_add(skip), len)?;
    let (skip, len) = span(to, wanted.bytes(), wanted.bytes(), length).ok_or_else(outside)?;
    let place = base.wrapping_add(skip);
    let mut out = words(&read(ctx, API, place, len)?);
    let starts = (0..).map(|index: usize| index.saturating_mul(host_len(source.stride)));
    for (start, room) in starts.zip(out.chunks_mut(host_len(wanted.bytes() / 4))) {
        let vertex = vertices.get(start..).and_then(|rest| rest.get(..host_len(layout.bytes()))).ok_or_else(outside)?;
        made.write(&words(vertex), wanted, flags & BARE != 0, room).ok_or_else(outside)?;
    }
    let bytes: Vec<u8> = out.into_iter().flat_map(u32::to_le_bytes).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(place), &bytes).or_unsupported(API, D3d8Case::UnwritableOut)?;
    Ok(Reply::Return(D3D_OK))
}
