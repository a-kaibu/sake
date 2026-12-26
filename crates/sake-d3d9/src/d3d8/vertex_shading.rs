//! IDirect3DDevice8::ProcessVertices の、頂点シェーダーを使う形。
//!
//! 入力は宣言の場所から流れを読み、命令の実行と出力の形は `sake_d3d9_core` に任せる。

use super::draw::{numbered_stream, read};
use super::shading::{Declaration, Element, Fault, parse_declaration, parse_vertex_code};
use super::state::Key;
use super::process::{store, words};
use super::{D3d8, INVALIDCALL};
use crate::d3d8::cases::D3d8Case;
use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::shader::vs::{CONSTANTS, INPUTS, Program};
use sake_d3d9_core::common::shader::{self, Value};
use sake_d3d9_core::d3d8::pipeline::shaded_view;
use sake_d3d9_core::d3d8::shaded::{counts, partial_colors, shaded};
use sake_raster::fixed3d::Layout;
use sake_ordered::BTreeMap;

const API: &str = "IDirect3DDevice8::ProcessVertices";

/// 一つの流れから読んだ `count` 頂点のバイトと歩幅。
struct Feed {
    stride: u32,
    bytes: Vec<u8>,
}

/// 据えている頂点シェーダー `handle` の宣言と命令。
///
/// # 契約
/// - 拒む: 作っていない番号か、コードの無いシェーダー (宣言だけの固定の計算) なら `End`
/// - 後: 読んだ宣言と命令 @test(sake::guests d3d8vs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn program(d3d: &D3d8, this: u32, handle: u32) -> Result<(Declaration, Program), End> {
    let refused = || unsupported(API, D3d8Case::DrawShader);
    let shader = d3d.device(API, this)?.vertex_shaders.get(&handle).filter(|shader| !shader.function.is_empty()).ok_or_else(refused)?;
    let accepted = |fault: Fault| unsupported(API, if let Fault::Unmeasured(case) = fault { case } else { D3d8Case::ShaderToken });
    let declaration = parse_declaration(&shader.declaration).map_err(accepted)?;
    let program = parse_vertex_code(&shader.function, declaration.inputs).map_err(accepted)?;
    Ok((declaration, program))
}

/// 装置の今の定数。
fn constants(d3d: &D3d8, this: u32) -> Result<[Value; CONSTANTS], End> {
    let state = &d3d.device(API, this)?.state;
    let mut constants = [[0.0; 4]; CONSTANTS];
    for (register, value) in (0..).zip(constants.iter_mut()) {
        for (at, lane) in value.iter_mut().enumerate() {
            *lane = f32::from_bits(state.word(Key::VertexConstant(register), at));
        }
    }
    Ok(constants)
}

/// 流れ `stream` の一つの頂点の中で、宣言が読む終わりの位置。
///
/// # 契約
/// - 後: その流れの要素の終わりの最大。要素がなければ 0 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの番号でも
fn vertex_end(elements: &[Element], stream: u32) -> u32 {
    let mut end = 0;
    for element in elements {
        if element.stream == stream {
            end = element.offset.saturating_add(element.format.size()).max(end);
        }
    }
    end
}

/// 宣言が読む流れごとの、`from` 番から `count` 個の頂点のバイト。
///
/// # 契約
/// - 拒む: 流れの外の頂点を読むなら `End`
/// - 後: 読んだバイト @test(sake::guests d3d8vsout::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn feeds(ctx: &mut Ctx<'_, '_, D3d8>, this: u32, declaration: &Declaration, from: u32, count: u32) -> Result<BTreeMap<u32, Feed>, End> {
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    let mut feeds = BTreeMap::new();
    for element in &declaration.elements {
        if feeds.contains_key(&element.stream) {
            continue;
        }
        let stream = numbered_stream(ctx.dll(), API, this, element.stream)?;
        let size = vertex_end(&declaration.elements, element.stream);
        let skip = from.checked_mul(stream.stride).ok_or_else(outside)?;
        let len = count.checked_sub(1).map_or(Some(0), |more| more.checked_mul(stream.stride)?.checked_add(size)).ok_or_else(outside)?;
        if skip.checked_add(len).is_none_or(|end| end > stream.length.unwrap_or(u32::MAX)) {
            return Err(outside());
        }
        let bytes = read(ctx, API, stream.base.wrapping_add(skip), len)?;
        feeds.insert(element.stream, Feed { stride: stream.stride, bytes });
    }
    Ok(feeds)
}

/// 流れ `feeds` の `index` 番の頂点の入力のレジスター。
fn inputs(declaration: &Declaration, feeds: &BTreeMap<u32, Feed>, index: u32) -> Option<[Value; INPUTS]> {
    let mut inputs = [[0.0; 4]; INPUTS];
    for element in &declaration.elements {
        let feed = feeds.get(&element.stream)?;
        let at = host_len(index.checked_mul(feed.stride)?.checked_add(element.offset)?);
        *inputs.get_mut(host_len(element.register))? = element.format.read(feed.bytes.get(at..)?)?;
    }
    Some(inputs)
}

/// 頂点シェーダーを据えた ProcessVertices。
///
/// # 契約
/// - 拒む: 測っていない形か状態、旗、流れか行き先のバッファの外の頂点なら `End`
/// - 後: 頂点ごとに命令を実行し、行き先へ出力を書いて D3D_OK。行き先が書く座標の組を同じ数で持たなければ何も書かずに INVALIDCALL @test(sake::guests d3d8vsout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
pub(super) fn shaded_vertices(ctx: &mut Ctx<'_, '_, D3d8>, (this, from, to, count, into, flags): (ComObject, u32, u32, u32, ComObject, u32)) -> Result<Reply, End> {
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    let unmeasured = |_: shader::Fault| unsupported(API, D3d8Case::ShaderToken);
    // D3DPV_DONOTCOPYDATA は頂点シェーダーでは測っていない。
    if flags != 0 {
        return Err(unsupported(API, D3d8Case::DrawState));
    }
    let device = ctx.dll().device(API, this.0)?;
    let handle = device.state.word(Key::VertexShader, 0);
    let (view, clips) = shaded_view(&device.state).ok_or(unsupported(API, D3d8Case::DrawState))?;
    let (declaration, program) = program(ctx.dll(), this.0, handle)?;
    let constants = constants(ctx.dll(), this.0)?;
    let buffer = ctx.dll().buffer(API, into.0)?;
    let (base, length) = (buffer.base.get(), buffer.length);
    let wanted = Layout::of(buffer.form).ok_or_else(outside)?;
    let written = program.written();
    let counts = counts(&written).map_err(unmeasured)?;
    if !wanted.takes_shaded(&counts) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if partial_colors(&written).iter().zip(wanted.colored()).any(|(&is_partial, held)| is_partial && held) {
        return Err(unsupported(API, D3d8Case::ShaderToken));
    }
    let feeds = feeds(ctx, this.0, &declaration, from, count)?;
    let stride = wanted.bytes();
    let skip = to.checked_mul(stride).ok_or_else(outside)?;
    let len = count.checked_mul(stride).ok_or_else(outside)?;
    if skip.checked_add(len).is_none_or(|end| end > length) {
        return Err(outside());
    }
    let place = base.wrapping_add(skip);
    let mut out = words(&read(ctx, API, place, len)?);
    for (index, room) in (0..count).zip(out.chunks_mut(host_len(stride / 4))) {
        let inputs = inputs(&declaration, &feeds, index).ok_or_else(outside)?;
        let made = program.run(&inputs, &constants).map_err(unmeasured)?;
        wanted.write_shaded(&shaded(&made, &counts), view, clips, room);
    }
    store(ctx, place, out)
}
