//! 頂点と番号の並びからの描画: DrawPrimitive・DrawIndexedPrimitive と、それぞれの UP。

mod calls;

pub(super) use self::calls::{draw_primitive, draw_indexed_primitive, draw_primitive_up, draw_indexed_primitive_up};

mod memory;

use self::memory::lift;

use self::memory::see_textures;

use self::memory::read_indices;

pub(super) use self::memory::{read, take_depths, put_depths};

mod held;

use self::held::held;
use sake_d3d9_core::d3d8::address::{Past, rebase};
use sake_d3d9_core::d3d8::draw::Array;
use sake_d3d9_core::d3d8::draw::Call;
use sake_d3d9_core::d3d8::draw::Indices;
use sake_raster::fixed3d::lines::Lines;
use sake::win::args::{ComObject, D3dFormat, DataLength, Index, ValueType};
use super::image::{D16_LOCKABLE, Image, Place, Spot, load, store};
use sake_raster::fixed3d::lines::{narrow, widened};
use super::state::{Key, set_value};
use sake_d3d9_core::common::indices;
use sake_raster::shading::indices::Width;
use sake_d3d9_core::d3d8::draw::{Plan, Reach, Refusal, Scene, bound, index_range, is_skipped};
use super::{D3D_OK, D3d8, INVALIDCALL};
use super::vertex_shading::{self, Form};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::fixed3d::{Depths, Format, Grain, Shaded, Target};
use sake::win::state;

/// 頂点の並び: ゲストのメモリの先頭と、頂点の間のバイト数と、読める頂点の数 (分からなければ `None`)。
#[derive(Clone, Copy, Debug)]
pub(super) struct Stream {
    /// 0 番の頂点の番地。
    pub(super) base: u32,
    /// 頂点の間のバイト数。
    pub(super) stride: u32,
    /// 並びのバイト数。
    pub(super) length: Option<u32>,
}

/// 深度の形式 `format` (D3DFORMAT) の細かさ。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: D24S8 と D24X8 は 24 ビット、D16 と D16_LOCKABLE は 16 ビット @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) const fn grain(format: u32) -> Option<Grain> {
    match format {
        75 | 77 => Some(Grain::TwentyFour),
        D16_LOCKABLE | 80 => Some(Grain::Sixteen),
        _ => None,
    }
}

/// 描かない理由 `refusal` の、`api` の止まり方。
///
/// # 契約
/// - 後: 理由ごとの扱わない使い方 @test(sake::guests d3d8draw::the_default_host_matches_windows)
fn refused(api: &'static str, refusal: Refusal) -> End {
    unsupported(api, match refusal {
        Refusal::Shader => D3d8Case::DrawShader,
        Refusal::State => D3d8Case::DrawState,
        Refusal::Texture => D3d8Case::DrawTexture,
        Refusal::Vertex => D3d8Case::DrawVertex,
    })
}

/// 描く先 `target` に、読んだ頂点を描く。`depth` は深度の面の形式。
///
/// # 契約
/// - 拒む: 装置でないか、[`Plan::paint`] の拒む描画なら `api` の `End`
/// - 後: 描けば D3D_OK、描けない組なら何も描かず INVALIDCALL @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&D3d8, &str, u32, &mut Target, Option<u32>, &Mesh) -> Result<u32, End>)]
fn paint(d3d: &D3d8, api: &'static str, this: u32, target: &mut Target<'_>, depth: Option<u32>, mesh: &Mesh<'_>) -> Result<u32, End> {
    let device = d3d.device(api, this)?;
    let textures = held(d3d, api, this)?;
    let palette: Option<Vec<[u8; 4]>> = device.palettes.get(&device.state.word(Key::Palette, 0)).map(|words| words.iter().map(|word| word.to_le_bytes()).collect());
    let shader = match device.state.word(Key::PixelShader, 0) {
        0 => None,
        handle => Some(device.pixel_shaders.get(&handle).ok_or(unsupported(api, D3d8Case::ShaderHandle))?.as_slice()),
    };
    let scene = Scene { state: &device.state, textures: &textures, palette: palette.as_deref(), depth, shader };
    let drawn = match mesh.vertices {
        Vertices::Read(bytes, reach) => mesh.plan.paint(&scene, target, bytes, reach),
        Vertices::Shaded(made, order) => mesh.plan.paint_shaded(&scene, target, made, order),
    }
    .map_err(|refusal| refused(api, refusal))?;
    Ok(if drawn { D3D_OK } else { INVALIDCALL })
}

/// 一回の描画の、描き方と読んだ頂点。
struct Mesh<'a> {
    /// 描き方。
    plan: Plan,
    /// 頂点。
    vertices: Vertices<'a>,
}

/// 描く頂点。
#[derive(Clone, Copy)]
enum Vertices<'a> {
    /// 読んだバイトと、読んだ範囲。
    Read(&'a [u8], &'a Reach),
    /// 頂点シェーダーの出力と、番号の並び。
    Shaded(&'a [Shaded], &'a [usize]),
}

/// 装置 `this` の描く先に `mesh` を描く。
///
/// # 契約
/// - 拒む: 装置でないか、[`paint`] の拒む描画なら `api` の `End`
/// - 後: [`paint`] の答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 順序: 描けなくても、取り出した画素は戻してから止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, &Mesh) -> Result<u32, End>)]
fn draw(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, mesh: &Mesh<'_>) -> Result<u32, End> {
    see_textures(ctx, api, this)?;
    let device = ctx.dll().device(api, this)?;
    let (target, depth) = (device.target, device.depth);
    // 描く先の面を段に持つテクスチャを同時に読む描画は測っていない。
    if ctx.dll().level(target).is_some_and(|level| bound(&device.state).contains(&level.texture)) {
        return Err(unsupported(api, D3d8Case::DrawTexture));
    }
    let form = depth.map(|depth| ctx.dll().image(api, depth).map(|image| image.shape)).transpose()?;
    let shape = ctx.dll().image(api, target)?.shape;
    let size = |side: u32| u16::try_from(side).or(Err(state("描く先の大きさ")));
    let (width, height, pitch) = (size(shape.width)?, size(shape.height)?, host_len(shape.rows().ok_or(state("面の行の幅"))?.0));
    let format = Format::of(shape.format).ok_or(unsupported(api, D3d8Case::DrawState))?;
    let deep = match form {
        Some(form) => Some((grain(form.format).ok_or(unsupported(api, D3d8Case::DrawState))?, host_len(form.width))),
        None => None,
    };
    let mut depths = match depth {
        Some(depth) => take_depths(ctx, api, depth)?,
        None => Vec::new(),
    };
    let mut pixels = lift(ctx, api, target)?;
    let under = deep.map(|(grain, pitch)| Depths { grain, pitch, pixels: &mut depths, stops_at_far: false });
    let done = paint(ctx.dll(), api, this, &mut Target { width, height, pitch, format, pixels: &mut pixels, depths: under }, form.map(|form| form.format), mesh);
    store(ctx, api, Spot::Object(target), pixels)?;
    if let Some(depth) = depth {
        put_depths(ctx, api, depth, depths)?;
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

/// 番号 `order` の頂点を、描き方 `plan` と頂点の作り方 `form` で描く。
///
/// # 契約
/// - 拒む: 頂点が並びの外か、読めないか、[`draw`] の拒む描画なら `api` の `End`
/// - 後: [`draw`] の答え @test(sake::guests d3d8draw::the_default_host_matches_windows) @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
fn draw_stream(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, (plan, form): (Plan, Form), streams: Streams, order: &[u32]) -> Result<u32, End> {
    let user = match streams {
        Streams::User(stream) => Some(stream),
        Streams::Bound => None,
    };
    let outside = || unsupported(api, D3d8Case::DrawVertex);
    match form {
        Form::Fixed(_) => {
            let stream = match user {
                Some(stream) => stream,
                None => stream(ctx.dll(), api, this)?,
            };
            let Some(reach) = plan.reach(order, stream.stride, stream.length).map_err(|refusal| refused(api, refusal))? else { return Ok(D3D_OK) };
            let from = Past { base: stream.base, skip: reach.skip }.checked().ok_or_else(outside)?;
            let vertices = read(ctx, api, from, reach.len)?;
            draw(ctx, api, this, &Mesh { plan, vertices: Vertices::Read(&vertices, &reach) })
        }
        Form::Declared { elements, .. } => {
            let Some(span) = Plan::span(order).map_err(|refusal| refused(api, refusal))? else { return Ok(D3D_OK) };
            let (bytes, stride) = vertex_shading::gathered(ctx, api, this, elements, (span.least, span.count), user)?;
            let reach = Reach::packed(Array { stride, len: u32::try_from(bytes.len()).or(Err(outside()))? }, span.order);
            draw(ctx, api, this, &Mesh { plan, vertices: Vertices::Read(&bytes, &reach) })
        }
        Form::Program(program) => {
            let Some(span) = Plan::span(order).map_err(|refusal| refused(api, refusal))? else { return Ok(D3D_OK) };
            let made = vertex_shading::run(ctx, api, this, &program, (span.least, span.count), user)?;
            draw(ctx, api, this, &Mesh { plan, vertices: Vertices::Shaded(&made, &span.order) })
        }
    }
}

/// 装置 `this` で `kind` を `count` 個描く描き方と、頂点の作り方。
///
/// # 契約
/// - 拒む: 装置でないか、[`vertex_shading::form`] か [`Plan::new`] の拒む描画なら `api` の `End`
/// - 後: 描き方。描くものが無ければ `None` @test(sake::guests d3d8draw::the_default_host_matches_windows)
fn planned(d3d: &D3d8, api: &'static str, this: u32, (kind, count): (u32, u32)) -> Result<Option<(Plan, Form)>, End> {
    if kind == 0 || count == 0 {
        // 描くものが無ければ、頂点の形は見ない。
        if Plan::new(Call { kind, count, fvf: None }).map_err(|refusal| refused(api, refusal))?.is_none() {
            return Ok(None);
        }
    }
    let form = vertex_shading::form(d3d, api, this)?;
    Ok(Plan::new(Call { kind, count, fvf: form.fvf() }).map_err(|refusal| refused(api, refusal))?.map(|plan| (plan, form)))
}

/// 装置 `this` の流れ 0。
///
/// # 契約
/// - 拒む: 装置でないか、頂点バッファを据えていなければ `api` の `End`
/// - 後: 頂点バッファの並び @test(sake::guests d3d8draw::the_default_host_matches_windows)
pub(super) fn stream(d3d: &D3d8, api: &'static str, this: u32) -> Result<Stream, End> {
    numbered_stream(d3d, api, this, 0)
}

/// 装置 `this` の流れ `number`。
///
/// # 契約
/// - 拒む: 装置でないか、バッファが据えられていなければ `End`
/// - 後: バッファの番地と長さと歩幅 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
pub(super) fn numbered_stream(d3d: &D3d8, api: &'static str, this: u32, number: u32) -> Result<Stream, End> {
    let state = &d3d.device(api, this)?.state;
    match state.word(Key::Stream(number), 0) {
        0 => Err(unsupported(api, D3d8Case::DrawVertex)),
        buffer => {
            let buffer = d3d.buffer(api, buffer)?;
            Ok(Stream { base: buffer.base.get(), stride: state.word(Key::Stream(number), 1), length: Some(buffer.length) })
        }
    }
}
