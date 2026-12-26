//! IDirect3DDevice8::ProcessVertices の、頂点シェーダーを使う形。
//!
//! 入力は宣言の場所から流れを読み、命令の実行と出力の形は `sake_d3d9_core` に任せる。

use super::draw::{Stream, numbered_stream, read};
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
use sake_d3d9_core::common::shader::input::Format;
use sake_d3d9_core::common::shader::{self, Value};
use sake_d3d9_core::d3d8::declared;
use sake_d3d9_core::d3d8::pipeline::shaded_view;
use sake_d3d9_core::d3d8::shaded::{counts, partial_colors, shaded};
use sake_raster::fixed3d::{Layout, Shaded};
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
fn program(d3d: &D3d8, api: &'static str, this: u32, handle: u32) -> Result<(Declaration, Program), End> {
    let refused = || unsupported(api, D3d8Case::DrawShader);
    let shader = d3d.device(api, this)?.vertex_shaders.get(&handle).filter(|shader| !shader.function.is_empty()).ok_or_else(refused)?;
    let accepted = |fault: Fault| unsupported(api, if let Fault::Unmeasured(case) = fault { case } else { D3d8Case::ShaderToken });
    let declaration = parse_declaration(&shader.declaration).map_err(accepted)?;
    let program = parse_vertex_code(&shader.function, declaration.inputs).map_err(accepted)?;
    Ok((declaration, program))
}

/// 装置の今の定数。
fn constants(d3d: &D3d8, api: &'static str, this: u32) -> Result<[Value; CONSTANTS], End> {
    let state = &d3d.device(api, this)?.state;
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
fn feeds(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, declaration: &Declaration, (from, count): (u32, u32), user: Option<Stream>) -> Result<BTreeMap<u32, Feed>, End> {
    let outside = || unsupported(api, D3d8Case::DrawVertex);
    let mut feeds = BTreeMap::new();
    for element in &declaration.elements {
        if feeds.contains_key(&element.stream) {
            continue;
        }
        // UP の描画の頂点は流れ 0 だけ。
        let stream = match user {
            Some(stream) if element.stream == 0 => stream,
            Some(_) => return Err(outside()),
            None => numbered_stream(ctx.dll(), api, this, element.stream)?,
        };
        let size = vertex_end(&declaration.elements, element.stream);
        let skip = from.checked_mul(stream.stride).ok_or_else(outside)?;
        let len = match count.checked_sub(1) {
            Some(more) => more.checked_mul(stream.stride).and_then(|bytes| bytes.checked_add(size)).ok_or_else(outside)?,
            None => 0,
        };
        let end = skip.checked_add(len).ok_or_else(outside)?;
        if stream.length.is_some_and(|length| end > length) {
            return Err(outside());
        }
        let bytes = read(ctx, api, stream.base.wrapping_add(skip), len)?;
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
    let (declaration, program) = program(ctx.dll(), API, this.0, handle)?;
    let constants = constants(ctx.dll(), API, this.0)?;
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
    let feeds = feeds(ctx, API, this.0, &declaration, (from, count), None)?;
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

/// 描画の頂点の作り方。
pub(super) enum Form {
    /// 固定の計算。頂点の形 (D3DFVF) の頂点をそのまま読む。
    Fixed(u32),
    /// 宣言だけのシェーダーの固定の計算。宣言の場所から読んだ値を、形 `fvf` の順につなぐ。
    Declared {
        /// つないだ頂点の形。
        fvf: u32,
        /// 読む場所 (番号の順)。
        elements: Vec<Element>,
    },
    /// 頂点シェーダーの命令の実行。
    Program(Box<(Declaration, Program)>),
}

impl Form {
    /// 固定の計算の頂点の形。命令を実行するなら `None`。
    ///
    /// # 契約
    /// - 後: 作り方の頂点の形 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの作り方でも
    pub(super) const fn fvf(&self) -> Option<u32> {
        match self {
            Form::Fixed(fvf) | Form::Declared { fvf, .. } => Some(*fvf),
            Form::Program(_) => None,
        }
    }
}

/// 装置 `this` が据えた頂点シェーダーの番号の、描画の頂点の作り方。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない宣言やコードなら `End`
/// - 後: 偶数の番号は頂点の形、宣言だけのシェーダーは宣言の形、他は命令 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの番号でも
pub(super) fn form(d3d: &D3d8, api: &'static str, this: u32) -> Result<Form, End> {
    let handle = d3d.device(api, this)?.state.word(Key::VertexShader, 0);
    if handle.is_multiple_of(2) {
        return Ok(Form::Fixed(handle));
    }
    let shader = d3d.device(api, this)?.vertex_shaders.get(&handle).ok_or(unsupported(api, D3d8Case::ShaderHandle))?;
    if !shader.function.is_empty() {
        return Ok(Form::Program(Box::new(program(d3d, api, this, handle)?)));
    }
    let refused = || unsupported(api, D3d8Case::DrawVertex);
    let declaration = parse_declaration(&shader.declaration).map_err(|_| refused())?;
    let mut elements = declaration.elements;
    elements.sort_by_key(|element| element.register);
    let wanted: Vec<(u32, Format)> = elements.iter().map(|element| (element.register, element.format)).collect();
    Ok(Form::Declared { fvf: declared::fvf(&wanted).ok_or_else(refused)?, elements })
}

/// 流れ `feeds` の `index` 番の頂点の、`elements` の順につないだバイト。
///
/// # 契約
/// - 拒む: 頂点が流れの外なら `None`
/// - 後: つないだバイト @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
fn joined(elements: &[Element], feeds: &BTreeMap<u32, Feed>, index: u32) -> Option<Vec<u8>> {
    let mut joined = Vec::new();
    for element in elements {
        let feed = feeds.get(&element.stream)?;
        let at = host_len(index.checked_mul(feed.stride)?.checked_add(element.offset)?);
        joined.extend_from_slice(feed.bytes.get(at..at.checked_add(host_len(element.format.size()))?)?);
    }
    Some(joined)
}

/// 宣言だけのシェーダーの描画が読む頂点を、番号の順に隙間なく並べたバイトと、一つの頂点のバイト数。
///
/// # 契約
/// - 拒む: 流れの外の頂点を読むなら `End`
/// - 後: 範囲 `span` の頂点 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
pub(super) fn gathered(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, elements: Vec<Element>, span: (u32, u32), user: Option<Stream>) -> Result<(Vec<u8>, u32), End> {
    let outside = || unsupported(api, D3d8Case::DrawVertex);
    let stride = elements.iter().map(|element| element.format.size()).sum();
    let declaration = Declaration { elements, ..Declaration::default() };
    let feeds = feeds(ctx, api, this, &declaration, span, user)?;
    let mut bytes = Vec::new();
    for index in 0..span.1 {
        bytes.extend(joined(&declaration.elements, &feeds, index).ok_or_else(outside)?);
    }
    Ok((bytes, stride))
}

/// 描画が読む頂点ごとに命令を実行した出力。
///
/// # 契約
/// - 拒む: 流れの外の頂点か、測っていない出力の形なら `End`
/// - 後: 範囲 `span` の頂点の出力 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
pub(super) fn run(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, (declaration, program): &(Declaration, Program), span: (u32, u32), user: Option<Stream>) -> Result<Vec<Shaded>, End> {
    let outside = || unsupported(api, D3d8Case::DrawVertex);
    let unmeasured = |_: shader::Fault| unsupported(api, D3d8Case::ShaderToken);
    let constants = constants(ctx.dll(), api, this)?;
    let written = program.written();
    let counts = counts(&written).map_err(unmeasured)?;
    if partial_colors(&written).contains(&true) {
        return Err(unsupported(api, D3d8Case::ShaderToken));
    }
    let feeds = feeds(ctx, api, this, declaration, span, user)?;
    let mut made = Vec::new();
    for index in 0..span.1 {
        let inputs = inputs(declaration, &feeds, index).ok_or_else(outside)?;
        made.push(shaded(&program.run(&inputs, &constants).map_err(unmeasured)?, &counts));
    }
    Ok(made)
}
