//! 頂点シェーダーの宣言の場所から流れを読むことと、頂点の作り方。
//!
//! 命令の実行と出力の形は [`crate::common::shader`] と [`crate::d3d8::shaded`] に任せる。

use sake_ordered::BTreeMap;
use sake_raster::fixed3d::Shaded;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::memory::read;
use super::{Drawn, Sight, Stream, numbered_stream, outside, refused, sight};
use crate::common::shader::input::Format;
use crate::common::shader::vs::{CONSTANTS, Program};
use crate::common::shader::{self, Value};
use crate::common::table::Table;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::declared;
use crate::d3d8::feed::{Feed, Reach, inputs, joined, vertex_end};
use crate::d3d8::reads::observed;
use crate::d3d8::shaded::{counts, partial_colors, shaded};
use crate::d3d8::shading::{Declaration, Element, Fault, parse_declaration, parse_vertex_code};
use crate::d3d8::state::Key;

/// 測っていないシェーダーの命令。
pub(super) fn unmeasured(_: shader::Fault) -> Halt {
    refused(D3d8Case::ShaderToken)
}

/// 据えている頂点シェーダー `handle` の宣言と命令。
///
/// # 契約
/// - 拒む: 作っていない番号か、コードの無いシェーダー (宣言だけの固定の計算) なら止まる
/// - 後: 読んだ宣言と命令 @test(sake::guests d3d8vs::the_default_host_matches_windows)
pub(super) fn program(device: Sight<'_>, handle: u32) -> Result<(Declaration, Program), Halt> {
    let shader = device.vertex_shaders.get(&handle).filter(|shader| !shader.function.is_empty()).ok_or_else(|| refused(D3d8Case::DrawShader))?;
    let accepted = |_: Fault| refused(D3d8Case::ShaderToken);
    let declaration = parse_declaration(&shader.declaration).map_err(accepted)?;
    let program = parse_vertex_code(&shader.function, declaration.inputs).map_err(accepted)?;
    Ok((declaration, program))
}

/// 装置の今の定数。
pub(super) fn constants(device: Sight<'_>) -> [Value; CONSTANTS] {
    let mut constants = [[0.0; 4]; CONSTANTS];
    for (register, value) in (0..).zip(constants.iter_mut()) {
        for (at, lane) in value.iter_mut().enumerate() {
            *lane = f32::from_bits(device.state.word(Key::VertexConstant(register), at));
        }
    }
    constants
}

/// 宣言が読む流れごとの、`from` 番から `count` 個の頂点のバイト。
///
/// # 契約
/// - 拒む: 流れの外の頂点を読むなら止まる
/// - 後: 読んだバイト @test(sake::guests d3d8vsout::the_default_host_matches_windows)
pub(super) fn feeds<K: Drawn>(objects: &Table<K>, guest: &mut Guest<'_>, this: u32, declaration: &Declaration, (from, count): (u32, u32), user: Option<Stream>) -> Result<BTreeMap<u32, Feed>, Halt> {
    let mut feeds = BTreeMap::new();
    for element in &declaration.elements {
        if feeds.contains_key(&element.stream) {
            continue;
        }
        // UP の描画の頂点は流れ 0 だけ。
        let stream = match user {
            Some(stream) if element.stream == 0 => stream,
            Some(_) => return Err(outside()),
            None => numbered_stream(objects, this, element.stream)?,
        };
        let size = vertex_end(&declaration.elements, element.stream);
        let reach = Reach { from, count, stride: stream.stride, size }.within(stream.length).ok_or_else(outside)?;
        let bytes = read(guest, reach.address(stream.base), reach.len)?;
        feeds.insert(element.stream, Feed { stride: stream.stride, bytes });
    }
    Ok(feeds)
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
    pub(super) const fn fvf(&self) -> Option<u32> {
        match self {
            Form::Fixed(fvf) | Form::Declared { fvf, .. } => Some(*fvf),
            Form::Program(_) => None,
        }
    }
}

/// 装置が据えた頂点シェーダーの番号の、描画の頂点の作り方。
///
/// # 契約
/// - 拒む: 測っていない宣言やコードなら止まる
/// - 後: 偶数の番号は頂点の形、宣言だけのシェーダーは宣言の形、他は命令 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
pub(super) fn form(device: Sight<'_>) -> Result<Form, Halt> {
    let handle = device.state.word(Key::VertexShader, 0);
    if handle.is_multiple_of(2) {
        return Ok(Form::Fixed(handle));
    }
    let shader = device.vertex_shaders.get(&handle).ok_or_else(|| refused(D3d8Case::ShaderHandle))?;
    if !shader.function.is_empty() {
        return Ok(Form::Program(Box::new(program(device, handle)?)));
    }
    let declaration = parse_declaration(&shader.declaration).map_err(|_| outside())?;
    let mut elements = declaration.elements;
    elements.sort_by_key(|element| element.register);
    let wanted: Vec<(u32, Format)> = elements.iter().map(|element| (element.register, element.format)).collect();
    Ok(Form::Declared { fvf: declared::fvf(&wanted).ok_or_else(outside)?, elements })
}

/// 宣言だけのシェーダーの描画が読む頂点を、番号の順に隙間なく並べたバイトと、一つの頂点のバイト数。
///
/// # 契約
/// - 拒む: 流れの外の頂点を読むなら止まる
/// - 後: 範囲 `span` の頂点 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
pub(super) fn gathered<K: Drawn>(objects: &Table<K>, guest: &mut Guest<'_>, this: u32, elements: Vec<Element>, span: (u32, u32), user: Option<Stream>) -> Result<(Vec<u8>, u32), Halt> {
    let stride = elements.iter().map(|element| element.format.size()).sum();
    let declaration = Declaration { elements, ..Declaration::default() };
    let feeds = feeds(objects, guest, this, &declaration, span, user)?;
    let mut bytes = Vec::new();
    for index in 0..span.1 {
        bytes.extend(joined(&declaration.elements, &feeds, index).ok_or_else(outside)?);
    }
    Ok((bytes, stride))
}

/// 描画が読む頂点ごとに命令を実行した出力。
///
/// # 契約
/// - 拒む: 流れの外の頂点か、測っていない出力の形か、一部だけ書いた色の書かない成分が画素に届きうるなら止まる
/// - 後: 範囲 `span` の頂点の出力 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
pub(super) fn run<K: Drawn>(objects: &Table<K>, guest: &mut Guest<'_>, this: u32, (declaration, program): &(Declaration, Program), span: (u32, u32), user: Option<Stream>) -> Result<Vec<Shaded>, Halt> {
    let constants = constants(sight(objects, this)?);
    let written = program.written();
    let counts = counts(&written).map_err(unmeasured)?;
    if partial_colors(&written).contains(&true) {
        // 画素シェーダーの読む成分は調べないので、据えていれば断る。
        let state = sight(objects, this)?.state;
        if state.word(Key::PixelShader, 0) != 0 || observed(state, &written) {
            return Err(refused(D3d8Case::ShaderToken));
        }
    }
    let feeds = feeds(objects, guest, this, declaration, span, user)?;
    let mut made = Vec::new();
    for index in 0..span.1 {
        let inputs = inputs(&declaration.elements, &feeds, index).ok_or_else(outside)?;
        made.push(shaded(&program.run(&inputs, &constants).map_err(unmeasured)?, &counts));
    }
    Ok(made)
}
