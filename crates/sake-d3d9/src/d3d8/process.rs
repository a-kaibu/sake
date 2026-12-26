//! IDirect3DDevice8::ProcessVertices: 流れ 0 の頂点を変換して、頂点バッファへ書く。

use sake::win::args::{ComObject, DataLength, Flags};
use super::draw::{read, stream};
use super::vertex_shading::shaded_vertices;
use super::state::Key;
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::d3d8::pipeline::process;
use sake_raster::fixed3d::Layout;

/// D3DPV_DONOTCOPYDATA。
const BARE: u32 = 1;
/// 頂点の後ろへはみ出しうるバイト数 (八つの段の四つずつの座標)。
const SPILL: u32 = 128;
/// 頂点に無い組を読む段の読むバイト数。
const STRAY: u32 = 8;

/// 頂点のバイト `bytes` の語。
///
/// # 契約
/// - 後: 小さい桁からの 4 バイトずつの語 @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも
pub(super) fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

/// IDirect3DDevice8::ProcessVertices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、頂点シェーダー、測っていない頂点の形か状態、流れか行き先のバッファの外の頂点なら `End`
/// - 後: 流れ 0 の `from` 番からの `count` 個を変換して、`into` の `to` 番から書いて D3D_OK。行き先が変換した位置を持たないか、書く座標が収まらないか、混ぜる重みが足りなければ何も書かずに INVALIDCALL。行き先の頂点に収まらない値は、バッファの中なら後ろへはみ出す @test(sake::guests d3d8process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, DataLength, ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn process_vertices(ctx: &mut Ctx<'_, '_, D3d8>, (this, from, to, count, into, flags): (ComObject, Va, Va, DataLength, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ProcessVertices";
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    let device = ctx.dll().device(API, this.0)?;
    let shader = device.state.word(Key::VertexShader, 0);
    if shader & 1 != 0 {
        return shaded_vertices(ctx, (this, from.get(), to.get(), count.0, into, flags.0));
    }
    let buffer = ctx.dll().buffer(API, into.0)?;
    let (base, length) = (buffer.base.get(), buffer.length);
    let (Some(layout), Some(wanted)) = (Layout::of(shader), Layout::of(buffer.form)) else {
        return Err(outside());
    };
    let made = process(&device.state, layout).ok_or(unsupported(API, D3d8Case::DrawState))?;
    if !made.fits(wanted) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let source = stream(ctx.dll(), API, this.0)?;
    // 並びの中の `count` 個の頂点の、先頭からのバイトの位置と長さ。
    let span = |first: u32, stride: u32, size: u32, length: u32| {
        let skip = first.checked_mul(stride)?;
        let len = match count.0.checked_sub(1) {
            Some(more) => more.checked_mul(stride)?.checked_add(size)?,
            None => 0,
        };
        (skip.checked_add(len)? <= length).then_some((skip, len))
    };
    // 据えた流れは並びの長さを持つ。
    let given = source.length.ok_or_else(outside)?;
    let (skip, len) = span(from.get(), source.stride, layout.bytes(), given).ok_or_else(outside)?;
    // 頂点に無い組を読む段は、最後の頂点の後ろの語も読む。
    let more = given.saturating_sub(skip.saturating_add(len)).min(STRAY);
    let bytes = read(ctx, API, source.base.wrapping_add(skip), len.saturating_add(more))?;
    let (skip, len) = span(to.get(), wanted.bytes(), wanted.bytes(), length).ok_or_else(outside)?;
    let place = base.wrapping_add(skip);
    // 行き先の組に収まらない座標は、最後の頂点の後ろへもはみ出す。
    let more = length.saturating_sub(skip.saturating_add(len)).min(SPILL);
    let mut out = words(&read(ctx, API, place, len.saturating_add(more))?);
    let one = host_len(layout.bytes().saturating_add(STRAY));
    let starts = (0..host_len(count.0)).map(|index: usize| index.saturating_mul(host_len(source.stride)));
    let vertices = starts.map(|start| bytes.get(start..).and_then(|rest| rest.get(..rest.len().min(one))).map(words)).collect::<Option<Vec<_>>>().ok_or_else(outside)?;
    made.write(&vertices, wanted, flags.0 & BARE != 0, &mut out).ok_or_else(outside)?;
    store(ctx, place, out)
}

/// 変換した頂点の語 `out` を `place` へ書いて D3D_OK。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 小さい桁から 4 バイトずつ書いた @test(sake::guests d3d8process::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも
pub(super) fn store(ctx: &mut Ctx<'_, '_, D3d8>, place: u32, out: Vec<u32>) -> Result<Reply, End> {
    let bytes: Vec<u8> = out.into_iter().flat_map(u32::to_le_bytes).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(place), &bytes).or_unsupported("IDirect3DDevice8::ProcessVertices", D3d8Case::UnwritableOut)?;
    Ok(Reply::Return(D3D_OK))
}
