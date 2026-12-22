//! 頂点と番号の並びからの描画: DrawPrimitive・DrawIndexedPrimitive と、それぞれの UP。

use super::image::{Image, Place, Shape as Form, Spot, load, store};
use super::pipeline::{colors, pipeline, stages_on};
use super::state::{Key, set_value};
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::fixed3d::{Depths, Format, Grain, Layout, Pipeline, Refusal, Shape, Target};
use crate::win::state;

/// D3DFMT_INDEX16。
const INDEX16: u32 = 101;
/// D3DFMT_INDEX32。
const INDEX32: u32 = 102;

/// 頂点の並び: ゲストのメモリの先頭と、頂点の間のバイト数と、読める頂点の数 (分からなければ `None`)。
#[derive(Clone, Copy, Debug)]
struct Stream {
    /// 0 番の頂点の番地。
    base: u32,
    /// 頂点の間のバイト数。
    stride: u32,
    /// 並びのバイト数。
    length: Option<u32>,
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
fn read(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, len: u32) -> Result<Vec<u8>, End> {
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
/// - 後: 使う段のテクスチャの初めの段は写しを持つ @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めの方の段だけ写して止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<(), End>)]
fn see_textures(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<(), End> {
    let state = &ctx.dll().device(api, this)?.state;
    let bound: Vec<u32> = (0..stages_on(state)).map(|stage| state.word(Key::Texture(stage), 0)).filter(|texture| *texture != 0).collect();
    for texture in bound {
        let first = ctx.dll().texture(api, texture)?.images.first();
        let Some(Image { shape, place: Place::Guest(base), seen: None, .. }) = first else { continue };
        let (from, len) = (base.get(), shape.bytes()?);
        let pixels = read(ctx, api, from, len)?;
        if let Some(image) = ctx.dll_mut().texture_mut(api, texture)?.images.first_mut() {
            image.seen = Some(pixels);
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
#[flux_rs::spec(fn(u32) -> Option<Grain>)]
pub(super) const fn grain(format: u32) -> Option<Grain> {
    match format {
        75 | 77 => Some(Grain::TwentyFour),
        80 => Some(Grain::Sixteen),
        _ => None,
    }
}

/// 形 `kind` の一回の描画の、頂点のバイトと番号の並び。
struct Mesh<'a> {
    /// 形。
    kind: Shape,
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
    let shader = device.state.word(Key::VertexShader, 0);
    if shader & 1 != 0 {
        return Err(unsupported(api, D3d8Case::DrawShader));
    }
    let vertex = || unsupported(api, D3d8Case::DrawVertex);
    let layout = Layout::of(shader).filter(|layout| layout.bytes() <= mesh.stride).ok_or_else(vertex)?;
    let palette = palette.unwrap_or_default();
    let made: Pipeline<'_> = pipeline(d3d, api, device, layout, &palette, depth)?;
    let vertices: Vec<&[u8]> = mesh.vertices.chunks_exact(host_len(mesh.stride.max(1))).collect();
    made.draw(target, layout, mesh.kind, (&vertices, mesh.order)).map(|()| D3D_OK).map_err(|refusal| match refusal {
        Refusal::Short | Refusal::NearLine | Refusal::DepthClip => vertex(),
    })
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

/// 頂点の並び `stream` の番号 `order` を、形 `kind` に組んで描く。
///
/// # 契約
/// - 拒む: 頂点が並びの外か、読めないか、[`draw`] の拒む描画なら `api` の `End`
/// - 後: [`draw`] の答え @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Shape, Stream, &[u32]) -> Result<u32, End>)]
fn draw_stream(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, kind: Shape, stream: Stream, order: &[u32]) -> Result<u32, End> {
    let outside = || unsupported(api, D3d8Case::DrawVertex);
    let (Some(least), Some(most)) = (order.iter().min(), order.iter().max()) else { return Ok(D3D_OK) };
    let first = least.checked_mul(stream.stride).ok_or_else(outside)?;
    let len = most.checked_sub(*least).and_then(|count| count.checked_add(1)).and_then(|count| count.checked_mul(stream.stride)).ok_or_else(outside)?;
    if stream.length.is_some_and(|length| first.checked_add(len).is_none_or(|end| end > length)) {
        return Err(outside());
    }
    let vertices = read(ctx, api, stream.base.checked_add(first).ok_or_else(outside)?, len)?;
    let order: Vec<usize> = order.iter().map(|index| host_len(index.wrapping_sub(*least))).collect();
    draw(ctx, api, this, &Mesh { kind, vertices: &vertices, stride: stream.stride, order: &order })
}

/// 装置 `this` が `kind` を `count` 個描けるか。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: 描いている間で、種類が在って、数が 0 でなく、頂点の形を据えていれば形と頂点の数 @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(&D3d8, &str, u32, (u32, u32)) -> Result<Option<(Shape, u32)>, End>)]
fn admitted(d3d: &D3d8, api: &'static str, this: u32, (kind, count): (u32, u32)) -> Result<Option<(Shape, u32)>, End> {
    let device = d3d.device(api, this)?;
    let ready = device.drawing && count != 0 && device.state.word(Key::VertexShader, 0) != 0;
    Ok(Shape::of(kind).filter(|_| ready).map(|shape| (shape, shape.vertices(count))))
}

/// 装置 `this` の流れ 0。
///
/// # 契約
/// - 拒む: 装置か頂点バッファでなければ `api` の `End`
/// - 後: 頂点バッファの並び。据えていなければ `None` @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d8, &str, u32) -> Result<Option<Stream>, End>)]
fn stream(d3d: &D3d8, api: &'static str, this: u32) -> Result<Option<Stream>, End> {
    let state = &d3d.device(api, this)?.state;
    match state.word(Key::Stream(0), 0) {
        0 => Ok(None),
        buffer => {
            let buffer = d3d.buffer(api, buffer)?;
            Ok(Some(Stream { base: buffer.base.get(), stride: state.word(Key::Stream(0), 1), length: Some(buffer.length) }))
        }
    }
}

/// IDirect3DDevice8::DrawPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、[`draw_stream`] の拒む描画なら `End`
/// - 後: 流れ 0 の `start` 番からの頂点を描いて D3D_OK。描いている間でない、無い種類、0 個、頂点の形か流れの無い描画は INVALIDCALL @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_primitive(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, start, count): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawPrimitive";
    let (Some((shape, vertices)), Some(stream)) = (admitted(ctx.dll(), API, this, (kind, count))?, stream(ctx.dll(), API, this)?) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let end = start.checked_add(vertices).ok_or(unsupported(API, D3d8Case::DrawVertex))?;
    let order: Vec<u32> = (start..end).collect();
    Ok(Reply::Return(draw_stream(ctx, API, this, shape, stream, &order)?))
}

/// IDirect3DDevice8::DrawIndexedPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、番号が番号のバッファの外か、[`draw_stream`] の拒む描画なら `End`
/// - 後: 番号のバッファの `start` 番からの番号に、SetIndices の足す番号を足した頂点を描いて D3D_OK。描いている間でない、無い種類、0 個、頂点の形か流れか番号のバッファの無い描画は INVALIDCALL @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_primitive(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, _least, _vertices, start, count): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawIndexedPrimitive";
    let state = &ctx.dll().device(API, this)?.state;
    let (indices, base) = (state.word(Key::Indices, 0), state.word(Key::Indices, 1));
    let (Some((shape, vertices)), Some(stream), true) = (admitted(ctx.dll(), API, this, (kind, count))?, stream(ctx.dll(), API, this)?, indices != 0) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let outside = || unsupported(API, D3d8Case::DrawVertex);
    let buffer = ctx.dll().buffer(API, indices)?;
    let (from, length, format) = (buffer.base.get(), buffer.length, buffer.form);
    let bytes = if format == INDEX16 { 2 } else { 4 };
    let skip = start.checked_mul(bytes).ok_or_else(outside)?;
    if vertices.checked_mul(bytes).and_then(|len| len.checked_add(skip)).is_none_or(|end| end > length) {
        return Err(outside());
    }
    let mut order = read_indices(ctx, API, from.checked_add(skip).ok_or_else(outside)?, vertices, format)?;
    for index in &mut order {
        *index = index.wrapping_add(base);
    }
    Ok(Reply::Return(draw_stream(ctx, API, this, shape, stream, &order)?))
}

/// ゲストのメモリの `from` から `stride` バイトおきの頂点を、番号 `order` の順に形 `kind` に組んで描き、流れ 0 を外す。
///
/// # 契約
/// - 拒む: [`draw_stream`] の拒む描画なら `api` の `End`
/// - 後: [`draw_stream`] の答え。流れ 0 は無い @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書くか、流れを外す途中で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Shape, (u32, u32), &[u32]) -> Result<u32, End>)]
fn draw_given(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, kind: Shape, (from, stride): (u32, u32), order: &[u32]) -> Result<u32, End> {
    let answer = draw_stream(ctx, api, this, kind, Stream { base: from, stride, length: None }, order)?;
    set_value(ctx, api, this, Key::Stream(0), vec![0, 0])?;
    Ok(answer)
}

/// IDirect3DDevice8::DrawPrimitiveUP。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、[`draw_stream`] の拒む描画なら `End`
/// - 後: ゲストのメモリの頂点を描き、流れ 0 を外して D3D_OK。描いている間でない、無い種類、0 個、頂点の形か頂点の無い描画は INVALIDCALL @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書くか、流れを外す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_primitive_up(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, count, from, stride): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawPrimitiveUP";
    let (Some((shape, vertices)), true) = (admitted(ctx.dll(), API, this, (kind, count))?, from != 0 && stride != 0) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let order: Vec<u32> = (0..vertices).collect();
    let answer = draw_given(ctx, API, this, shape, (from, stride), &order)?;
    Ok(Reply::Return(answer))
}

/// IDirect3DDevice8::DrawIndexedPrimitiveUP。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、[`draw_stream`] の拒む描画なら `End`
/// - 後: ゲストのメモリの頂点と番号で描き、流れ 0 と番号のバッファを外して D3D_OK。描いている間でない、無い種類、0 個、頂点の形・頂点・番号の無い描画、番号でない形式は INVALIDCALL @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた画素を書くか、流れを外す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_primitive_up(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, _least, _vertices, count, indices, format, from, stride): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DrawIndexedPrimitiveUP";
    let given = from != 0 && stride != 0 && indices != 0 && matches!(format, INDEX16 | INDEX32);
    let (Some((shape, vertices)), true) = (admitted(ctx.dll(), API, this, (kind, count))?, given) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let order = read_indices(ctx, API, indices, vertices, format)?;
    let answer = draw_given(ctx, API, this, shape, (from, stride), &order)?;
    set_value(ctx, API, this, Key::Indices, vec![0, 0])?;
    Ok(Reply::Return(answer))
}
