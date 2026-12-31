//! IDirect3DDevice8::ProcessVertices: 流れ 0 の頂点を変換して、頂点バッファへ書く。

use sake_raster::fixed3d::Layout;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::feeds::{constants, feeds, program, unmeasured};
use super::memory::read;
use super::{Drawn, numbered_stream, outside, refused, sight, va, halted};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::common::table::Table;
use crate::d3d8::buffer::Buffer;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::feed::{Reach, Strided, Tail, Vertex, inputs, strided, vertex_words, words};
use crate::d3d8::pipeline::{process, refused_blend, shaded_view};
use crate::d3d8::resource::Resourcing;
use crate::d3d8::shaded::{counts, partial_colors, shaded};
use crate::d3d8::state::Key;

/// D3DPV_DONOTCOPYDATA。
const BARE: u32 = 1;
/// 頂点の後ろへはみ出しうるバイト数 (八つの段の四つずつの座標)。
const SPILL: u32 = 128;
/// 頂点に無い組を読む段の読むバイト数。
const STRAY: u32 = 8;

/// ProcessVertices の引数の、装置より後。
#[derive(Clone, Copy)]
struct Run {
    from: u32,
    to: u32,
    count: u32,
    into: u32,
    flags: u32,
}

/// 行き先のバッファの番地と長さと形。
fn destination<K: Drawn>(objects: &Table<K>, into: u32) -> Result<(u32, u32, u32), Halt> {
    let Buffer { base, length, form, .. } = objects.get(&into).and_then(|object| object.kind.buffer()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    Ok((base.get(), *length, *form))
}

/// 変換した頂点の語 `out` を `place` へ書いて D3D_OK。
fn written(guest: &mut Guest<'_>, place: u32, out: Vec<u32>) -> Result<Answer, Halt> {
    let bytes: Vec<u8> = out.into_iter().flat_map(u32::to_le_bytes).collect();
    guest.write(va(place), &bytes).map_err(|_| refused(D3d8Case::UnwritableOut))?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::ProcessVertices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない頂点の形か状態、流れか行き先のバッファの外の頂点なら止まる
/// - 後: 流れ 0 の `from` 番からの `count` 個を変換して、`into` の `to` 番から書いて D3D_OK。行き先が変換した位置を持たないか、書く座標が収まらないか、混ぜる重みが足りなければ何も書かずに INVALIDCALL。行き先の頂点に収まらない値は、バッファの中なら後ろへはみ出す @test(super::tests::only_a_device_draws) @test(sake::guests d3d8process::the_default_host_matches_windows) @test(sake::guests d3d8vsout::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn process_vertices<K: Drawn>(state: Resourcing<'_, K>, (this, from, to, count, into, flags): (ComObject, Va, Va, DataLength, ComObject, Flags)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let run = Run { from: from.get(), to: to.get(), count: count.0, into: into.0, flags: flags.0 };
    if sight(objects, this.0)?.state.word(Key::VertexShader, 0) & 1 == 0 { fixed(objects, &mut guest, this.0, run) } else { shaded_vertices(objects, &mut guest, this.0, run) }
}

/// 固定の計算の ProcessVertices。
fn fixed<K: Drawn>(objects: &Table<K>, guest: &mut Guest<'_>, this: u32, Run { from, to, count, into, flags }: Run) -> Result<Answer, Halt> {
    let device = sight(objects, this)?;
    let (base, length, form) = destination(objects, into)?;
    let (Some(layout), Some(wanted)) = (Layout::of(device.state.word(Key::VertexShader, 0)), Layout::of(form)) else {
        return Err(outside());
    };
    if let Some(refusal) = refused_blend(device.state, layout) {
        return Err(halted(refusal));
    }
    let made = process(device.state, layout).ok_or_else(|| refused(D3d8Case::DrawState))?;
    if !made.fits(wanted) {
        return Ok(Answer::new(INVALIDCALL));
    }
    let source = numbered_stream(objects, this, 0)?;
    // 据えた流れは並びの長さを持つ。
    let given = source.length.ok_or_else(outside)?;
    let read_from = Reach { from, count, stride: source.stride, size: layout.bytes() }.within(Some(given)).ok_or_else(outside)?;
    // 頂点に無い組を読む段は、最後の頂点の後ろの語も読む。
    let bytes = read(guest, read_from.address(source.base), read_from.with_tail(Tail { length: given, most: STRAY }))?;
    let room = Reach { from: to, count, stride: wanted.bytes(), size: wanted.bytes() }.within(Some(length)).ok_or_else(outside)?;
    let place = room.address(base);
    // 行き先の組に収まらない座標は、最後の頂点の後ろへもはみ出す。
    let mut out = words(&read(guest, place, room.with_tail(Tail { length, most: SPILL }))?);
    let one = Vertex { layout: layout.bytes(), stray: STRAY }.size();
    let vertices = strided(&bytes, Strided { count, stride: source.stride, size: one }).ok_or_else(outside)?;
    made.write(&vertices, wanted, flags & BARE != 0, &mut out).ok_or_else(outside)?;
    written(guest, place, out)
}

/// 頂点シェーダーを据えた ProcessVertices。
///
/// # 契約
/// - 拒む: 測っていない形か状態、旗、流れか行き先のバッファの外の頂点なら止まる
/// - 後: 頂点ごとに命令を実行し、行き先へ出力を書いて D3D_OK。行き先が書く座標の組を同じ数で持たなければ何も書かずに INVALIDCALL @test(sake::guests d3d8vsout::the_default_host_matches_windows)
fn shaded_vertices<K: Drawn>(objects: &Table<K>, guest: &mut Guest<'_>, this: u32, Run { from, to, count, into, flags }: Run) -> Result<Answer, Halt> {
    // D3DPV_DONOTCOPYDATA は頂点シェーダーでは測っていない。
    if flags != 0 {
        return Err(refused(D3d8Case::DrawState));
    }
    let device = sight(objects, this)?;
    let (view, clips) = shaded_view(device.state).ok_or_else(|| refused(D3d8Case::DrawState))?;
    let (declaration, program) = program(device, device.state.word(Key::VertexShader, 0))?;
    let constants = constants(device);
    let (base, length, form) = destination(objects, into)?;
    let wanted = Layout::of(form).ok_or_else(outside)?;
    let outputs = program.written();
    let counts = counts(&outputs).map_err(unmeasured)?;
    if !wanted.takes_shaded(&counts) {
        return Ok(Answer::new(INVALIDCALL));
    }
    if partial_colors(&outputs).iter().zip(wanted.colored()).any(|(&is_partial, held)| is_partial && held) {
        return Err(refused(D3d8Case::ShaderToken));
    }
    let feeds = feeds(objects, guest, this, &declaration, (from, count), None)?;
    let stride = wanted.bytes();
    let reach = Reach { from: to, count, stride, size: stride }.within(Some(length)).ok_or_else(outside)?;
    let place = reach.address(base);
    let mut out = words(&read(guest, place, reach.len)?);
    for (index, room) in (0..count).zip(out.chunks_mut(vertex_words(stride))) {
        let inputs = inputs(&declaration.elements, &feeds, index).ok_or_else(outside)?;
        let made = program.run(&inputs, &constants).map_err(unmeasured)?;
        wanted.write_shaded(&shaded(&made, &counts), view, clips, room);
    }
    written(guest, place, out)
}
