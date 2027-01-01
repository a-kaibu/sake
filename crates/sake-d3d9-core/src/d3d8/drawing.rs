//! 四つの Draw と ProcessVertices: 装置の流れと据えた物から頂点を読み、描く先へ描く。
//!
//! 画素の規則は [`super::draw`] が持つ。実機 (guest/d3d8scene.golden・d3d8draw.golden)。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_raster::fixed3d::{Depths, Format, Shaded, Target};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::bound::Bindable;
use super::buffer::Buffered;
use super::cases::D3d8Case;
use super::clear::grain;
use super::draw::{Array, Call, Plan, Reach, Refusal, Scene, bound};
use super::lock::Latching;
use super::pixels::{put_depths, store, take_depths};
use super::query::Pictured;
use super::shader::VertexShader;
use super::state::{Key, State};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

pub mod calls;
mod feeds;
mod memory;
pub mod processing;
#[cfg(test)]
mod tests;

use self::feeds::Form;

/// 描画が装置から読むもの。
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    /// 装置の状態。
    pub state: &'a State,
    /// 番号からパレットへ。
    pub palettes: &'a BTreeMap<u32, Vec<u32>>,
    /// 番号から頂点シェーダーへ。
    pub vertex_shaders: &'a BTreeMap<u32, VertexShader>,
    /// 番号から画素シェーダーのコードの語へ。
    pub pixel_shaders: &'a BTreeMap<u32, Vec<u32>>,
    /// 今の描く先のオブジェクト。
    pub target: u32,
    /// 今の深度の面のオブジェクト。
    pub depth: Option<u32>,
}

/// 描画が種類に尋ねること。
pub trait Drawn: Latching + Buffered + Bindable {
    /// IDirect3DDevice8 なら、描画の読むもの。
    fn sight(&self) -> Option<Sight<'_>>;

    /// テクスチャの `level` 番目の段の画素。ゲストのメモリの段は写し。画素が無ければ `None`。
    fn texels(&self, level: usize) -> Option<&[u8]>;
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 描かない理由 `refusal` の止まり方。
fn halted(refusal: Refusal) -> Halt {
    refused(match refusal {
        Refusal::Shader => D3d8Case::DrawShader,
        Refusal::State => D3d8Case::DrawState,
        Refusal::Texture => D3d8Case::DrawTexture,
        Refusal::Vertex => D3d8Case::DrawVertex,
        Refusal::IndexedBlend => D3d8Case::IndexedBlend,
        Refusal::PackedWeight => D3d8Case::PackedWeight,
        Refusal::ShaderPlane => D3d8Case::ShaderPlane,
    })
}

/// 頂点の足りないか、測っていない頂点の形の描画。
fn outside() -> Halt {
    refused(D3d8Case::DrawVertex)
}

/// 装置 `this` の描画の読むもの。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 装置の中身 @test(tests::only_a_device_draws)
fn sight<K: Drawn>(objects: &Table<K>, this: u32) -> Result<Sight<'_>, Halt> {
    objects.get(&this).and_then(|object| object.kind.sight()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// 頂点の並び: ゲストのメモリの先頭と、頂点の間のバイト数と、読める頂点の数 (分からなければ `None`)。
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    /// 0 番の頂点の番地。
    pub base: u32,
    /// 頂点の間のバイト数。
    pub stride: u32,
    /// 並びのバイト数。
    pub length: Option<u32>,
}

/// 装置 `this` の流れ `number`。
///
/// # 契約
/// - 拒む: 装置でないか、バッファが据えられていなければ止まる
/// - 後: バッファの番地と長さと歩幅 @test(tests::a_stream_is_its_buffer)
fn numbered_stream<K: Drawn>(objects: &Table<K>, this: u32, number: u32) -> Result<Stream, Halt> {
    let state = sight(objects, this)?.state;
    match state.word(Key::Stream(number), 0) {
        0 => Err(outside()),
        found => {
            let buffer = objects.get(&found).and_then(|object| object.kind.buffer()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
            Ok(Stream { base: buffer.base.get(), stride: state.word(Key::Stream(number), 1), length: Some(buffer.length) })
        }
    }
}

/// 描く頂点。
#[derive(Clone, Copy)]
enum Vertices<'a> {
    /// 読んだバイトと、読んだ範囲。
    Read(&'a [u8], &'a Reach),
    /// 頂点シェーダーの出力と、番号の並び。
    Shaded(&'a [Shaded], &'a [usize]),
}

/// 一回の描画の、描き方と読んだ頂点。
#[derive(Clone, Copy)]
struct Mesh<'a> {
    /// 描き方。
    plan: Plan,
    /// 頂点。
    vertices: Vertices<'a>,
}

/// 描く先 `target` に、読んだ頂点を描く。`depth` は深度の面の形式。
///
/// # 契約
/// - 拒む: 装置でないか、[`Plan::paint`] の拒む描画なら止まる
/// - 後: 描けば D3D_OK、描けない組なら何も描かず INVALIDCALL @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn paint<K: Drawn>(objects: &mut Table<K>, this: u32, target: &mut Target<'_>, depth: Option<u32>, mesh: Mesh<'_>) -> Result<u32, Halt> {
    let shapes = memory::shapes(objects, this)?;
    let objects = &*objects;
    let device = sight(objects, this)?;
    let textures = memory::held(objects, &shapes)?;
    let palette: Option<Vec<[u8; 4]>> = device.palettes.get(&device.state.word(Key::Palette, 0)).map(|words| words.iter().map(|word| word.to_le_bytes()).collect());
    let shader = match device.state.word(Key::PixelShader, 0) {
        0 => None,
        handle => Some(device.pixel_shaders.get(&handle).ok_or_else(|| refused(D3d8Case::ShaderHandle))?.as_slice()),
    };
    let scene = Scene { state: device.state, textures: &textures, palette: palette.as_deref(), depth, shader };
    let drawn = match mesh.vertices {
        Vertices::Read(bytes, reach) => mesh.plan.paint(&scene, target, bytes, reach),
        Vertices::Shaded(made, order) => mesh.plan.paint_shaded(&scene, target, made, order),
    }
    .map_err(halted)?;
    Ok(if drawn { D3D_OK } else { INVALIDCALL })
}

/// 装置 `this` の描く先に `mesh` を描く。
///
/// # 契約
/// - 拒む: 装置でないか、[`paint`] の拒む描画なら止まる
/// - 後: [`paint`] の答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 順序: 描けなくても、取り出した画素は戻してから止まる
fn draw<K: Drawn>(objects: &mut Table<K>, guest: &mut Guest<'_>, this: u32, mesh: Mesh<'_>) -> Result<u32, Halt> {
    memory::see_textures(objects, guest, this)?;
    let device = sight(objects, this)?;
    let (target, depth, used) = (device.target, device.depth, bound(device.state));
    // 描く先の面を段に持つテクスチャを同時に読む描画は測っていない。
    if let Some(Pictured::Level { texture, .. }) = objects.get(&target).map(|object| object.kind.pictured())
        && used.contains(&texture)
    {
        return Err(refused(D3d8Case::DrawTexture));
    }
    let form = depth.map(|depth| memory::shape(objects, depth)).transpose()?;
    let shape = memory::shape(objects, target)?;
    let size = |side: u32| u16::try_from(side).or(Err(Halt::Broken(Broken::State("描く先の大きさ"))));
    let pitch = host_len(shape.rows().ok_or(Halt::Broken(Broken::State("面の行の幅")))?.0);
    let (width, height) = (size(shape.width)?, size(shape.height)?);
    let format = Format::of(shape.format).ok_or_else(|| refused(D3d8Case::DrawState))?;
    let deep = match form {
        Some(form) => Some((grain(form.format).ok_or_else(|| refused(D3d8Case::DrawState))?, host_len(form.width))),
        None => None,
    };
    let mut depths = match depth {
        Some(depth) => take_depths(objects, guest, depth)?,
        None => Vec::new(),
    };
    let (at, mut pixels) = memory::lift(objects, guest, target)?;
    let under = deep.map(|(grain, pitch)| Depths { grain, pitch, pixels: &mut depths, stops_at_far: false });
    let done = paint(objects, this, &mut Target { width, height, pitch, format, pixels: &mut pixels, depths: under }, form.map(|form| form.format), mesh);
    store(objects, guest, at, pixels)?;
    if let Some(depth) = depth {
        put_depths(objects, guest, depth, depths)?;
    }
    done
}

/// 描画の頂点の読み先。
#[derive(Clone, Copy)]
enum Streams {
    /// 据えた流れ。
    Bound,
    /// UP の描画の、ゲストのメモリの流れ 0。
    User(Stream),
}

/// 番号 `order` の頂点を、描き方と頂点の作り方 `planned` で描く。
///
/// # 契約
/// - 拒む: 頂点が並びの外か、読めないか、[`draw`] の拒む描画なら止まる
/// - 後: [`draw`] の答え @test(sake::guests d3d8draw::the_default_host_matches_windows) @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
fn draw_stream<K: Drawn>(objects: &mut Table<K>, guest: &mut Guest<'_>, this: u32, (plan, form): (Plan, Form), streams: Streams, order: &[u32]) -> Result<u32, Halt> {
    let user = match streams {
        Streams::User(stream) => Some(stream),
        Streams::Bound => None,
    };
    match form {
        Form::Fixed(_) => {
            let stream = match user {
                Some(stream) => stream,
                None => numbered_stream(objects, this, 0)?,
            };
            let Some(reach) = plan.reach(order, stream.stride, stream.length).map_err(halted)? else { return Ok(D3D_OK) };
            let from = super::address::Past { base: stream.base, skip: reach.skip }.checked().ok_or_else(outside)?;
            let vertices = memory::read(guest, from, reach.len)?;
            draw(objects, guest, this, Mesh { plan, vertices: Vertices::Read(&vertices, &reach) })
        }
        Form::Declared { elements, .. } => {
            let Some(span) = Plan::span(order).map_err(halted)? else { return Ok(D3D_OK) };
            let (bytes, stride) = feeds::gathered(objects, guest, this, elements, (span.least, span.count), user)?;
            let reach = Reach::packed(Array { stride, len: u32::try_from(bytes.len()).or(Err(outside()))? }, span.order);
            draw(objects, guest, this, Mesh { plan, vertices: Vertices::Read(&bytes, &reach) })
        }
        Form::Program(program) => {
            let Some(span) = Plan::span(order).map_err(halted)? else { return Ok(D3D_OK) };
            let made = feeds::run(objects, guest, this, &program, (span.least, span.count), user)?;
            draw(objects, guest, this, Mesh { plan, vertices: Vertices::Shaded(&made, &span.order) })
        }
    }
}

/// 装置 `this` で `kind` を `count` 個描く描き方と、頂点の作り方。
///
/// # 契約
/// - 拒む: 装置でないか、[`feeds::form`] か [`Plan::new`] の拒む描画なら止まる
/// - 後: 描き方。描くものが無ければ `None` @test(tests::nothing_to_draw_is_not_planned)
fn planned<K: Drawn>(objects: &Table<K>, this: u32, (kind, count): (u32, u32)) -> Result<Option<(Plan, Form)>, Halt> {
    let device = sight(objects, this)?;
    if kind == 0 || count == 0 {
        // 描くものが無ければ、頂点の形は見ない。
        if Plan::new(Call { kind, count, fvf: None }).map_err(halted)?.is_none() {
            return Ok(None);
        }
    }
    let form = feeds::form(device)?;
    Ok(Plan::new(Call { kind, count, fvf: form.fvf() }).map_err(halted)?.map(|plan| (plan, form)))
}

/// ゲストの番地。
const fn va(at: u32) -> Va {
    Va::new(at)
}
