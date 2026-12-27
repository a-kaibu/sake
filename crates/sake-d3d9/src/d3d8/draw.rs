//! 頂点と番号の並びからの描画: DrawPrimitive・DrawIndexedPrimitive と、それぞれの UP。

use sake_d3d9_core::d3d8::address::{Past, rebase};
use sake::win::args::{ComObject, D3dFormat, DataLength, Index, ValueType};
use super::image::{D16_LOCKABLE, Image, Place, Spot, load, store};
use sake_d3d9_core::d3d8::depth::{narrow, widened};
use super::texture::Layout as Kind;
use super::state::{Key, set_value};
use sake_d3d9_core::common::indices;
use sake_raster::shading::indices::Width;
use sake_d3d9_core::d3d8::draw::{Held, Plan, Reach, Refusal, Scene, bound, index_range, is_skipped};
use super::{D3D_OK, D3d8, INVALIDCALL};
use super::vertex_shading::{self, Form};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::fixed3d::{Depths, Format, Grain, Level, Shaded, Target};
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

/// `len` バイトを `from` から読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 読んだバイト @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, len: u32) -> Result<Vec<u8>, End> {
    abi::read_vec(ctx.process(), ctx.env(), Va::new(from), host_len(len)).or_unsupported(api, D3d8Case::UnreadableArgs)
}

/// `from` からの `len` バイトの、幅 `width` の番号。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 並びの順の番号 @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Width) -> Result<Vec<u32>, End>)]
fn read_indices(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, len: u32, width: Width) -> Result<Vec<u32>, End> {
    Ok(width.numbers(&read(ctx, api, from, len)?))
}

/// 装置 `this` の使う段のテクスチャの、ゲストのメモリの画素を写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、読めない画素なら `api` の `End`
/// - 後: 使う段のテクスチャのどの大きさも写しを持つ @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めの方の段だけ写して止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<(), End>)]
fn see_textures(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<(), End> {
    let state = &ctx.dll().device(api, this)?.state;
    for texture in bound(state).into_iter().filter(|texture| *texture != 0) {
        let mut unseen = Vec::new();
        for (index, image) in ctx.dll().texture(api, texture)?.images.iter().enumerate() {
            if let Image { shape, place: Place::Guest(base), seen: None, .. } = image {
                unseen.push((index, base.get(), shape.bytes().ok_or(sake::win::state("面のバイト数"))?));
            }
        }
        for (index, from, len) in unseen {
            let pixels = read(ctx, api, from, len)?;
            if let Some(image) = ctx.dll_mut().texture_mut(api, texture)?.images.get_mut(index) {
                image.seen = Some(pixels);
            }
        }
    }
    Ok(())
}

/// 描く先の面 `target` の画素を取り出す。
///
/// # 契約
/// - 拒む: 面でないか、読めなければ `api` の `End`
/// - 後: 画素。ホストのメモリの面は空になる (描いた後に [`store`] で戻す) @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Vec<u8>, End>)]
fn lift(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, target: u32) -> Result<Vec<u8>, End> {
    if let Place::Host(pixels) = &mut Spot::Object(target).look_mut(ctx.dll_mut(), api)?.place {
        return Ok(std::mem::take(pixels));
    }
    load(ctx, api, Spot::Object(target))
}

/// 深度の面 `depth` の画素を、描くときの置き場として取り出す。[`put_depths`] で戻すまで面の置き場は空である。
///
/// # 契約
/// - 拒む: 深度の面でなければ `api` の `End`
/// - 後: 画素ごとの深度とステンシル。CPU が Lock できる面はゲストのメモリの画素から作る @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8depth::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Vec<u32>, End>)]
pub(super) fn take_depths(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, depth: u32) -> Result<Vec<u32>, End> {
    let image = ctx.dll_mut().image_mut(api, depth)?;
    let (shape, format) = (image.shape, image.shape.format);
    match &mut image.place {
        Place::Depth(pixels) => Ok(std::mem::take(pixels)),
        Place::Guest(_) if format == D16_LOCKABLE => {
            let pixels = load(ctx, api, Spot::Object(depth))?;
            let (pitch, _) = shape.rows().ok_or(state("面の行の幅"))?;
            Ok(widened(&pixels, host_len(pitch), host_len(shape.width)))
        }
        Place::Guest(_) | Place::Host(_) => Err(unsupported(api, D3d8Case::DrawState)),
    }
}

/// [`take_depths`] で取り出した置き場 `depths` を深度の面 `depth` へ戻す。
///
/// # 契約
/// - 拒む: 深度の面でなければ `api` の `End`
/// - 後: 面の深度が `depths` @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8depth::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリへ書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Vec<u32>) -> Result<(), End>)]
pub(super) fn put_depths(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, depth: u32, depths: Vec<u32>) -> Result<(), End> {
    let image = ctx.dll_mut().image_mut(api, depth)?;
    let shape = image.shape;
    match &mut image.place {
        Place::Depth(pixels) => {
            *pixels = depths;
            Ok(())
        }
        Place::Guest(_) if shape.format == D16_LOCKABLE => {
            let mut pixels = load(ctx, api, Spot::Object(depth))?;
            let (pitch, _) = shape.rows().ok_or(state("面の行の幅"))?;
            narrow(&depths, &mut pixels, host_len(pitch), host_len(shape.width));
            store(ctx, api, Spot::Object(depth), pixels)
        }
        Place::Guest(_) | Place::Host(_) => Err(unsupported(api, D3d8Case::DrawState)),
    }
}

/// 深度の形式 `format` (D3DFORMAT) の細かさ。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: D24S8 と D24X8 は 24 ビット、D16 と D16_LOCKABLE は 16 ビット @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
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

/// 段の中身 `image` の、標本の元。
///
/// # 契約
/// - 拒む: 画素が無いか、大きさが 16 ビットに収まらなければ `None`
/// - 後: 大きさと画素 @test(sake::guests d3d8mip::the_default_host_matches_windows)
fn level(image: &Image) -> Option<Level<'_>> {
    let Image { shape, place, seen, .. } = image;
    let texels = match (place, seen) {
        (Place::Host(pixels), _) | (Place::Guest(_), Some(pixels)) => pixels.as_slice(),
        (Place::Guest(_), None) | (Place::Depth(_), _) => return None,
    };
    let (pitch, _) = shape.rows()?;
    Some(Level { width: u16::try_from(shape.width).ok()?, height: u16::try_from(shape.height).ok()?, pitch: host_len(pitch), texels })
}

/// 装置 `this` の使う段ごとの、据えたテクスチャ。
///
/// # 契約
/// - 拒む: 装置でないか、据えた物がテクスチャでなければ `api` の `End`
/// - 後: 段の順のテクスチャ @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn held<'a>(d3d: &'a D3d8, api: &'static str, this: u32) -> Result<Vec<Option<Held<'a>>>, End> {
    let mut stages = Vec::new();
    for texture in bound(&d3d.device(api, this)?.state) {
        stages.push(if texture == 0 {
            None
        } else {
            let texture = d3d.texture(api, texture)?;
            let first = texture.first().ok_or(state("段の無いテクスチャ"))?;
            Some(Held { flat: texture.layout == Kind::Flat, format: first.format, lod: texture.lod, levels: texture.images.iter().map(level).collect() })
        });
    }
    Ok(stages)
}

/// 描く先 `target` に、読んだ頂点を描く。`depth` は深度の面の形式。
///
/// # 契約
/// - 拒む: 装置でないか、[`Plan::paint`] の拒む描画なら `api` の `End`
/// - 後: 描けば D3D_OK、描けない組なら何も描かず INVALIDCALL @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: target
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
/// - 順序: 描けなくても、取り出した画素は戻してから止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
    let under = deep.map(|(grain, pitch)| Depths { grain, pitch, pixels: &mut depths });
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (外なら拒む)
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
            let reach = Reach::packed(stride, u32::try_from(bytes.len()).or(Err(outside()))?, span.order);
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
fn planned(d3d: &D3d8, api: &'static str, this: u32, (kind, count): (u32, u32)) -> Result<Option<(Plan, Form)>, End> {
    if kind == 0 || count == 0 {
        // 描くものが無ければ、頂点の形は見ない。
        if Plan::new(kind, count, None).map_err(|refusal| refused(api, refusal))?.is_none() {
            return Ok(None);
        }
    }
    let form = vertex_shading::form(d3d, api, this)?;
    Ok(Plan::new(kind, count, form.fvf()).map_err(|refusal| refused(api, refusal))?.map(|plan| (plan, form)))
}

/// 装置 `this` の流れ 0。
///
/// # 契約
/// - 拒む: 装置でないか、頂点バッファを据えていなければ `api` の `End`
/// - 後: 頂点バッファの並び @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn stream(d3d: &D3d8, api: &'static str, this: u32) -> Result<Stream, End> {
    numbered_stream(d3d, api, this, 0)
}

/// 装置 `this` の流れ `number`。
///
/// # 契約
/// - 拒む: 装置でないか、バッファが据えられていなければ `End`
/// - 後: バッファの番地と長さと歩幅 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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

/// IDirect3DDevice8::DrawPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、[`planned`]・[`stream`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: 流れ 0 の `start` 番からの頂点を描いて D3D_OK。描くものが無くても D3D_OK @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_primitive(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, start, count): (ComObject, ValueType, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawPrimitive";
    let Some(planned) = planned(ctx.dll(), API, this.0, (kind.0, count.0))? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let order = planned.0.run(start.0).map_err(|refusal| refused(API, refusal))?;
    Ok(Reply::Return(draw_stream(ctx, API, this.0, planned, Streams::Bound, &order)?))
}

/// IDirect3DDevice8::DrawIndexedPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、番号のバッファを据えていないか、番号がその外か、[`planned`]・[`stream`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: 番号のバッファの `start` 番からの番号に、SetIndices の足す番号を足した頂点を描いて D3D_OK。描くものが無いか、頂点を CPU で処理する装置で頂点の数 `used` が 0 なら、何も描かず D3D_OK @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, DataLength, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_primitive(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, _least, used, start, count): (ComObject, ValueType, Index, DataLength, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawIndexedPrimitive";
    let Some(planned) = planned(ctx.dll(), API, this.0, (kind.0, count.0))? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let state = &ctx.dll().device(API, this.0)?.state;
    if is_skipped(state, used.0) {
        return Ok(Reply::Return(D3D_OK));
    }
    let (indices, base) = (state.word(Key::Indices, 0), state.word(Key::Indices, 1));
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    if indices == 0 {
        return Err(outside());
    }
    let buffer = ctx.dll().buffer(API, indices)?;
    let (from, length, format) = (buffer.base.get(), buffer.length, buffer.form);
    let width = indices::width(format).ok_or_else(outside)?;
    let (skip, len) = index_range(width, (start.0, planned.0.vertices()), length).map_err(|refusal| refused(API, refusal))?;
    let mut order = read_indices(ctx, API, Past { base: from, skip }.checked().ok_or_else(outside)?, len, width)?;
    rebase(&mut order, base);
    Ok(Reply::Return(draw_stream(ctx, API, this.0, planned, Streams::Bound, &order)?))
}

/// IDirect3DDevice8::DrawPrimitiveUP。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、頂点の番地が 0 か、[`planned`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: ゲストのメモリの `from` から `stride` バイトおきの頂点を描き、流れ 0 を外して D3D_OK。描くものが無くても流れは外れる @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書くか、流れを外す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_primitive_up(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, count, from, stride): (ComObject, ValueType, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawPrimitiveUP";
    let answer = match planned(ctx.dll(), API, this.0, (kind.0, count.0))? {
        Some(_) if from.get() == 0 => return Err(unsupported(API, D3d8Case::DrawVertex)),
        Some(planned) => {
            let order: Vec<u32> = (0..planned.0.vertices()).collect();
            draw_stream(ctx, API, this.0, planned, Streams::User(Stream { base: from.get(), stride: stride.0, length: None }), &order)?
        }
        None => D3D_OK,
    };
    set_value(ctx, API, this.0, Key::Stream(0), vec![0, 0])?;
    Ok(Reply::Return(answer))
}

/// IDirect3DDevice8::DrawIndexedPrimitiveUP。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、頂点か番号の番地が 0 か、番号でない形式か、[`planned`]・[`draw_stream`] の拒む描画なら `End`
/// - 後: ゲストのメモリの頂点と番号で描き、流れ 0 と番号のバッファを外して D3D_OK。描くものが無いか、頂点を CPU で処理する装置で頂点の数 `used` が 0 なら描かない @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書くか、流れを外す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_primitive_up(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, _least, used, count, indices, format, from, stride): (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawIndexedPrimitiveUP";
    let skipped = is_skipped(&ctx.dll().device(API, this.0)?.state, used.0);
    let answer = match planned(ctx.dll(), API, this.0, (kind.0, count.0))?.filter(|_| !skipped) {
        Some(_) if from.get() == 0 || indices.get() == 0 => return Err(unsupported(API, D3d8Case::DrawVertex)),
        Some(planned) => {
            let width = indices::width(format.0).ok_or(unsupported(API, D3d8Case::DrawVertex))?;
            let (_, len) = index_range(width, (0, planned.0.vertices()), u32::MAX).map_err(|refusal| refused(API, refusal))?;
            let order = read_indices(ctx, API, indices.get(), len, width)?;
            draw_stream(ctx, API, this.0, planned, Streams::User(Stream { base: from.get(), stride: stride.0, length: None }), &order)?
        }
        None => D3D_OK,
    };
    set_value(ctx, API, this.0, Key::Stream(0), vec![0, 0])?;
    set_value(ctx, API, this.0, Key::Indices, vec![0, 0])?;
    Ok(Reply::Return(answer))
}
