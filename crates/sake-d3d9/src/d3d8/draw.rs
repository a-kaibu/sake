//! 頂点と番号の並びからの描画: DrawPrimitive・DrawIndexedPrimitive と、それぞれの UP。

use sake::win::args::{ComObject, D3dFormat, DataLength, Index, ValueType};
use super::image::{Image, Place, Shape as Form, Spot, load, store};
use super::pipeline::{colors, pipeline, stages_on};
use super::state::{Key, set_value};
use sake_d3d9_core::d3d8::state::SOFTWARE_VERTICES;
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::fixed3d::{Depths, Format, Grain, Layout, Pipeline, Shape, Target};
use sake::win::state;

/// D3DFMT_INDEX16。
const INDEX16: u32 = 101;
/// D3DFMT_INDEX32。
const INDEX32: u32 = 102;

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

/// `from` からの `count` 個の、形式 `format` の番号。
///
/// # 契約
/// - 拒む: 番号の形式でないか、読めなければ `api` の `End`
/// - 後: 並びの順の番号 @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32) -> Result<Vec<u32>, End>)]
fn read_indices(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, count: u32, format: u32) -> Result<Vec<u32>, End> {
    let len = |bytes: u32| count.checked_mul(bytes).ok_or(unsupported(api, D3d8Case::DrawVertex));
    match format {
        INDEX16 => Ok(read(ctx, api, from, len(2)?)?.as_chunks::<2>().0.iter().map(|bytes| u32::from(u16::from_le_bytes(*bytes))).collect()),
        INDEX32 => Ok(read(ctx, api, from, len(4)?)?.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect()),
        _ => Err(unsupported(api, D3d8Case::DrawVertex)),
    }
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
    let bound: Vec<u32> = (0..stages_on(state)).map(|stage| state.word(Key::Texture(stage), 0)).filter(|texture| *texture != 0).collect();
    for texture in bound {
        let mut unseen = Vec::new();
        for (index, image) in ctx.dll().texture(api, texture)?.images.iter().enumerate() {
            if let Image { shape, place: Place::Guest(base), seen: None, .. } = image {
                unseen.push((index, base.get(), shape.bytes()?));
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

/// 深度の面 `depth` の画素の置き場。
///
/// # 契約
/// - 拒む: 面でない、CPU が Lock できる深度の面なら `api` の `End`
/// - 後: 画素の置き場 @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d8, &str, u32) -> Result<&mut Vec<u32>, End>)]
pub(super) fn buried<'a>(d3d: &'a mut D3d8, api: &'static str, depth: u32) -> Result<&'a mut Vec<u32>, End> {
    match &mut d3d.image_mut(api, depth)?.place {
        Place::Depth(pixels) => Ok(pixels),
        Place::Guest(_) | Place::Host(_) => Err(unsupported(api, D3d8Case::DrawState)),
    }
}

/// 深度の形式 `format` (D3DFORMAT) の細かさ。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: D24S8 と D24X8 は 24 ビット、D16 は 16 ビット @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
pub(super) const fn grain(format: u32) -> Option<Grain> {
    match format {
        75 | 77 => Some(Grain::TwentyFour),
        80 => Some(Grain::Sixteen),
        _ => None,
    }
}

/// 形 `kind` の一回の描画の、頂点のバイトと番号の並び。
struct Mesh<'a> {
    /// 描き方。
    plan: Plan,
    /// 読んだ頂点のバイト。
    vertices: &'a [u8],
    /// 頂点の間のバイト数。
    stride: u32,
    /// `vertices` の中の頂点の番号の並び。
    order: &'a [usize],
}

/// 描く先 `target` に描く。`depth` は深度の面の形。
///
/// # 契約
/// - 拒む: 画素を測っていない状態・頂点・テクスチャなら `api` の `End`
/// - 後: 覆った画素だけ変わって D3D_OK。据えていないパレットのテクスチャは何も描かず INVALIDCALL @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: target
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d8, &str, u32, &mut Target, Option<Form>, &Mesh) -> Result<u32, End>)]
fn paint(d3d: &D3d8, api: &'static str, this: u32, target: &mut Target<'_>, depth: Option<Form>, mesh: &Mesh<'_>) -> Result<u32, End> {
    let device = d3d.device(api, this)?;
    let palette = colors(device);
    let indexed = (0..stages_on(&device.state)).map(|stage| device.state.word(Key::Texture(stage), 0)).filter(|texture| *texture != 0);
    for texture in indexed {
        let format = d3d.texture(api, texture)?.first().and_then(|shape| Format::of(shape.format));
        if palette.is_none() && format.is_some_and(Format::is_indexed) {
            return Ok(INVALIDCALL);
        }
    }
    let Plan { kind, layout, .. } = mesh.plan;
    let palette = palette.unwrap_or_default();
    let made: Pipeline<'_> = pipeline(d3d, api, device, layout, &palette, depth)?;
    // 頂点の間が頂点より狭ければ、隣の頂点と重なるバイトを読む。
    let starts = (0..mesh.vertices.len()).step_by(host_len(mesh.stride.max(1)));
    let vertices: Vec<&[u8]> = starts.map_while(|start| mesh.vertices.get(start..)?.get(..host_len(layout.bytes()))).collect();
    made.draw(target, layout, kind, (&vertices, mesh.order)).map(|drawn| if drawn { D3D_OK } else { INVALIDCALL }).ok_or_else(|| unsupported(api, D3d8Case::DrawVertex))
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
    if let Some(level) = ctx.dll().level(target) {
        let state = &device.state;
        if (0..stages_on(state)).any(|stage| state.word(Key::Texture(stage), 0) == level.texture) {
            return Err(unsupported(api, D3d8Case::DrawTexture));
        }
    }
    let form = depth.map(|depth| ctx.dll().image(api, depth).map(|image| image.shape)).transpose()?;
    let shape = ctx.dll().image(api, target)?.shape;
    let size = |side: u32| u16::try_from(side).or(Err(state("描く先の大きさ")));
    let (width, height, pitch) = (size(shape.width)?, size(shape.height)?, host_len(shape.rows()?.0));
    let format = Format::of(shape.format).ok_or(unsupported(api, D3d8Case::DrawState))?;
    let deep = match form {
        Some(form) => Some((grain(form.format).ok_or(unsupported(api, D3d8Case::DrawState))?, host_len(form.width))),
        None => None,
    };
    let mut depths = match depth {
        Some(depth) => std::mem::take(buried(ctx.dll_mut(), api, depth)?),
        None => Vec::new(),
    };
    let mut pixels = lift(ctx, api, target)?;
    let under = deep.map(|(grain, pitch)| Depths { grain, pitch, pixels: &mut depths });
    let done = paint(ctx.dll(), api, this, &mut Target { width, height, pitch, format, pixels: &mut pixels, depths: under }, form, mesh);
    store(ctx, api, Spot::Object(target), pixels)?;
    if let Some(depth) = depth {
        *buried(ctx.dll_mut(), api, depth)? = depths;
    }
    done
}

/// 頂点の並び `stream` の番号 `order` を、描き方 `plan` で描く。
///
/// # 契約
/// - 拒む: 頂点が並びの外か、読めないか、[`draw`] の拒む描画なら `api` の `End`
/// - 後: [`draw`] の答え @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Plan, Stream, &[u32]) -> Result<u32, End>)]
fn draw_stream(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, plan: Plan, stream: Stream, order: &[u32]) -> Result<u32, End> {
    let outside = || unsupported(api, D3d8Case::DrawVertex);
    let (Some(least), Some(most)) = (order.iter().min(), order.iter().max()) else { return Ok(D3D_OK) };
    let first = least.checked_mul(stream.stride).ok_or_else(outside)?;
    let len = most.checked_sub(*least).and_then(|count| count.checked_mul(stream.stride)).and_then(|len| len.checked_add(plan.layout.bytes())).ok_or_else(outside)?;
    if stream.length.is_some_and(|length| first.checked_add(len).is_none_or(|end| end > length)) {
        return Err(outside());
    }
    let vertices = read(ctx, api, stream.base.checked_add(first).ok_or_else(outside)?, len)?;
    // 間が 0 なら、どの番号も初めの頂点。
    let order: Vec<usize> = order.iter().map(|index| if stream.stride == 0 { 0 } else { host_len(index.wrapping_sub(*least)) }).collect();
    draw(ctx, api, this, &Mesh { plan, vertices: &vertices, stride: stream.stride, order: &order })
}

/// 一回の描画の描き方。
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// 形。
    kind: Shape,
    /// 頂点の形。
    layout: Layout,
    /// 使う頂点の数。
    vertices: u32,
}

/// 装置 `this` で `kind` を `count` 個描く描き方。
///
/// # 契約
/// - 拒む: 装置でない、D3DPRIMITIVETYPE の外の種類、頂点の形を据えていないか測っていないなら `api` の `End`
/// - 後: 描き方。種類が 0 か数が 0 なら、描くものは無い @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
fn planned(d3d: &D3d8, api: &'static str, this: u32, (kind, count): (u32, u32)) -> Result<Option<Plan>, End> {
    let shader = d3d.device(api, this)?.state.word(Key::VertexShader, 0);
    if kind == 0 || (count == 0 && Shape::of(kind).is_some()) {
        return Ok(None);
    }
    if shader & 1 != 0 {
        return Err(unsupported(api, D3d8Case::DrawShader));
    }
    let (Some(kind), Some(layout)) = (Shape::of(kind), Layout::of(shader)) else {
        return Err(unsupported(api, D3d8Case::DrawVertex));
    };
    Ok(Some(Plan { kind, layout, vertices: kind.vertices(count) }))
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
    let state = &d3d.device(api, this)?.state;
    match state.word(Key::Stream(0), 0) {
        0 => Err(unsupported(api, D3d8Case::DrawVertex)),
        buffer => {
            let buffer = d3d.buffer(api, buffer)?;
            Ok(Stream { base: buffer.base.get(), stride: state.word(Key::Stream(0), 1), length: Some(buffer.length) })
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
    let Some(plan) = planned(ctx.dll(), API, this.0, (kind.0, count.0))? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let stream = stream(ctx.dll(), API, this.0)?;
    let end = start.0.checked_add(plan.vertices).ok_or(unsupported(API, D3d8Case::DrawVertex))?;
    let order: Vec<u32> = (start.0..end).collect();
    Ok(Reply::Return(draw_stream(ctx, API, this.0, plan, stream, &order)?))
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
    let Some(plan) = planned(ctx.dll(), API, this.0, (kind.0, count.0))? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let state = &ctx.dll().device(API, this.0)?.state;
    if used.0 == 0 && state.word(Key::Render(SOFTWARE_VERTICES), 0) != 0 {
        return Ok(Reply::Return(D3D_OK));
    }
    let (indices, base) = (state.word(Key::Indices, 0), state.word(Key::Indices, 1));
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    if indices == 0 {
        return Err(outside());
    }
    let stream = stream(ctx.dll(), API, this.0)?;
    let buffer = ctx.dll().buffer(API, indices)?;
    let (from, length, format) = (buffer.base.get(), buffer.length, buffer.form);
    let bytes = if format == INDEX16 { 2 } else { 4 };
    let skip = start.0.checked_mul(bytes).ok_or_else(outside)?;
    if plan.vertices.checked_mul(bytes).and_then(|len| len.checked_add(skip)).is_none_or(|end| end > length) {
        return Err(outside());
    }
    let mut order = read_indices(ctx, API, from.checked_add(skip).ok_or_else(outside)?, plan.vertices, format)?;
    for index in &mut order {
        *index = index.wrapping_add(base);
    }
    Ok(Reply::Return(draw_stream(ctx, API, this.0, plan, stream, &order)?))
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
        Some(plan) => {
            let order: Vec<u32> = (0..plan.vertices).collect();
            draw_stream(ctx, API, this.0, plan, Stream { base: from.get(), stride: stride.0, length: None }, &order)?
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
    let skipped = used.0 == 0 && ctx.dll().device(API, this.0)?.state.word(Key::Render(SOFTWARE_VERTICES), 0) != 0;
    let answer = match planned(ctx.dll(), API, this.0, (kind.0, count.0))?.filter(|_| !skipped) {
        Some(_) if from.get() == 0 || indices.get() == 0 => return Err(unsupported(API, D3d8Case::DrawVertex)),
        Some(plan) => {
            let order = read_indices(ctx, API, indices.get(), plan.vertices, format.0)?;
            draw_stream(ctx, API, this.0, plan, Stream { base: from.get(), stride: stride.0, length: None }, &order)?
        }
        None => D3D_OK,
    };
    set_value(ctx, API, this.0, Key::Stream(0), vec![0, 0])?;
    set_value(ctx, API, this.0, Key::Indices, vec![0, 0])?;
    Ok(Reply::Return(answer))
}
