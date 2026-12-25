//! IDirect3DDevice9::DrawPrimitive と DrawPrimitiveUP: 状態と頂点から三角形を組み、描く先の面 ([`Drawing`]) に溜める。
//!
//! 実機 (guest/d3d9draw.golden、guest/d3d9coord.golden、guest/d3d9state.golden、guest/d3d9frame.golden): 場面の中で一度描いた後は場面の外でも描き、個数 0 は何もせず D3D_OK。
//! 画素の規則は状態の組ごとに測ったものだけを持ち、他の組は止める。

use sake::win::args::{ComObject, DataLength, Index, ValueType};
use std::rc::Rc;

use sake_d3d9_core::d3d9::bits::{A8R8G8B8, X8R8G8B8};
use super::copy::texels;
use super::image::{POOL_MANAGED, Shape, Spot};
use super::rendertarget::Viewport;
use super::state::{Key, STREAMS, State, Z_ENABLE, layout, set_value};
use super::texture::{Form, Place, Texture};
use super::update::refresh;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_raster::drawing::{Corner, Filter, Mesh, Pipeline, Shade, Sheet, Stroke, DrawWords};
use sake_raster::single::trunc_i32;
use sake::win::state;

/// 画素を測った頂点の形 (D3DFVF)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vertex {
    /// D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1。
    Plain,
    /// D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_SPECULAR | D3DFVF_TEX1。
    Specular,
}

impl Vertex {
    /// D3DFVF の語 `fvf` の形。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない形なら `None`
    /// - 後: 語の並びの形 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    const fn from_fvf(fvf: u32) -> Option<Self> {
        match fvf {
            0x144 => Some(Vertex::Plain),
            0x1C4 => Some(Vertex::Specular),
            _ => None,
        }
    }

    /// 頂点一つのバイト数。
    #[flux_rs::spec(fn(Self) -> usize{v: v == 28 || v == 32})]
    const fn bytes(self) -> usize {
        match self {
            Vertex::Plain => 28,
            Vertex::Specular => 32,
        }
    }
}

/// 頂点の位置の大きさの限り。
const FARTHEST: f32 = 16384.0;

/// 画素を測った値に決まっている描画の状態 (D3DRENDERSTATETYPE と値)。
const FIXED: [(u32, u32); 11] = [
    (8, 3),     // FILLMODE = SOLID
    (9, 2),     // SHADEMODE = GOURAUD
    (26, 0),    // DITHERENABLE
    (28, 0),    // FOGENABLE
    (52, 0),    // STENCILENABLE
    (128, 0),   // WRAP0
    (168, 0xF), // COLORWRITEENABLE
    (171, 1),   // BLENDOP = ADD
    (174, 0),   // SCISSORTESTENABLE
    (194, 0),   // SRGBWRITEENABLE
    (206, 0),   // SEPARATEALPHABLENDENABLE
];
/// 画素を測った値に決まっている標本の取り方 (D3DSAMPLERSTATETYPE と値)。
const FIXED_SAMPLER: [(u32, u32); 4] = [
    (7, 0),  // MIPFILTER = NONE
    (8, 0),  // MIPMAPLODBIAS
    (9, 0),  // MAXMIPLEVEL
    (11, 0), // SRGBTEXTURE
];

/// 状態 `state` の描き方。`depth` は深度の面を持つ装置か。
///
/// # 契約
/// - 拒む: 画素を測っていない組なら `None`
/// - 後: 状態の値の [`Pipeline::of`] @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態はどの値でも (測っていない組は拒む)
fn pipeline_of(state: &State, depth: bool) -> Option<Pipeline> {
    let render = |index: u32| state.word(Key::Render(index));
    let stage = |index: u32| state.word(Key::Stage(0, index));
    let sampler = |index: u32| state.word(Key::Sampler(0, index));
    let fixed = FIXED.iter().all(|(index, value)| render(*index) == Some(*value));
    let plain = FIXED_SAMPLER.iter().all(|(index, value)| sampler(*index) == Some(*value));
    // 深度の面が無ければ深度の検査は無い。
    let flat = !depth || state.word(Z_ENABLE) == Some(0);
    let last = state.word(Key::Stage(1, 1)) == Some(1);
    // 流れの割合と面の分け方は、頂点の選び方を変える。
    let even = (0..STREAMS).all(|stream| state.word(Key::Frequency(stream)) == Some(1)) && state.word(Key::Patch) == Some(0);
    // 据えたシェーダーは、段と形の代わりに色と位置を決める。
    let unshaded = state.bound(Key::VertexShader).is_none() && state.bound(Key::PixelShader).is_none();
    if !(fixed && plain && flat && last && even && unshaded) {
        return None;
    }
    Pipeline::of(&DrawWords {
        cull: render(22)?,
        blend: [render(27)?, render(19)?, render(20)?],
        test: [render(15)?, render(24)?, render(25)?],
        specular: render(29)? != 0,
        color: [stage(1)?, stage(2)?, stage(3)?],
        alpha: [stage(4)?, stage(5)?, stage(6)?],
        address: [sampler(1)?, sampler(2)?],
        filter: [sampler(5)?, sampler(6)?],
    })
}

/// 形 `vertex` の頂点一つのバイト列から。
///
/// # 契約
/// - 拒む: 短いか、奥行きが 0 から 1 でないか、同次座標の逆数が 1 でないか、位置が ±16384 の外なら `None`
/// - 後: 位置は 1/256 画素へ、半分は偶数へ丸めたもの @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (測っていない頂点は拒む)
fn corner(bytes: &[u8], vertex: Vertex) -> Option<Corner> {
    let mut words = bytes.as_chunks::<4>().0.iter().copied();
    let [x, y, z, rhw] = [words.next()?, words.next()?, words.next()?, words.next()?].map(f32::from_le_bytes);
    let color = words.next()?;
    let glow = match vertex {
        Vertex::Plain => [0; 4],
        Vertex::Specular => words.next()?,
    };
    let uv = [words.next()?, words.next()?].map(f32::from_le_bytes);
    let near = |at: f32| at.abs() <= FARTHEST;
    if !(0.0..=1.0).contains(&z) || rhw != 1.0 || !near(x) || !near(y) || !uv.iter().copied().all(near) {
        return None;
    }
    let snap = |at: f32| i64::from(trunc_i32((at * 256.0).round_ties_even()));
    Some(Corner { x: snap(x), y: snap(y), place: [x, y], color, glow, uv })
}

/// 形 `shape` で画素 `pixels` のテクスチャの標本の元。
///
/// # 契約
/// - 拒む: 大きさが 16 ビットに収まらないか、点の標本で大きさが 2 の冪でなければ `None`
/// - 後: 状態の取り方で標本するテクスチャ @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
fn sampled(shape: Shape, texels: Rc<Vec<u8>>, pipeline: Pipeline) -> Option<Sheet> {
    if pipeline.filter == Filter::Point && !(shape.width.is_power_of_two() && shape.height.is_power_of_two()) {
        return None;
    }
    Some(Sheet {
        width: u16::try_from(shape.width).ok()?,
        height: u16::try_from(shape.height).ok()?,
        texels,
        alpha: shape.has_alpha(),
        address: pipeline.address,
        filter: pipeline.filter,
        mixing: shape.mixing(),
    })
}

/// 据えたテクスチャ `texture` の今の画素と形。MANAGED なら装置の写しを書き換えた所だけ合わせ ([`refresh`])、他は [`texels`]。
///
/// # 契約
/// - 拒む: DEFAULT でも MANAGED でもないか Lock しているテクスチャ、読めない画素なら `api` の `End`
/// - 後: 今の画素の全て。前に渡した写しと同じ中身なら、その写しを分け持つ @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しを合わせる途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(Shape, Rc<Vec<u8>>), End>)]
fn bound_texels(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, texture: u32) -> Result<(Shape, Rc<Vec<u8>>), End> {
    let spot = Spot::Level(texture, Place::FIRST);
    let level = spot.image(ctx.dll(), api)?;
    let shape = level.shape;
    if shape.pool != POOL_MANAGED || !level.idle() {
        let in_memory = level.memory().is_some();
        let (shape, pixels) = texels(ctx, api, spot, D3d9Case::DrawTexture)?;
        // ホストに置いた画素はもう 32 ビットの色。
        let pixels = if in_memory { shape.unpacked(pixels)? } else { pixels };
        return Ok((shape, pixels));
    }
    refresh(ctx, api, texture)?;
    Ok((shape, Rc::clone(&ctx.dll().texture(api, texture)?.shown)))
}

/// 三角形を組む図形の並び (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Primitive {
    /// D3DPT_TRIANGLELIST。
    List,
    /// D3DPT_TRIANGLESTRIP。
    Strip,
    /// D3DPT_TRIANGLEFAN。
    Fan,
}

impl Primitive {
    /// D3DPRIMITIVETYPE の語 `kind` の並び。
    ///
    /// # 契約
    /// - 拒む: 点と線 (1 から 3) と 7 より大きい語なら `api` の `End`
    /// - 後: 三角形の並び。使われない 0 と 7 は何も描かない `None` @test(sake::guests d3d9copy::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも (測っていない種類は拒む)
    pub(super) fn from_word(api: &'static str, kind: u32) -> Result<Option<Self>, End> {
        match kind {
            0 | 7 => Ok(None),
            4 => Ok(Some(Primitive::List)),
            5 => Ok(Some(Primitive::Strip)),
            6 => Ok(Some(Primitive::Fan)),
            _ => Err(unsupported(api, D3d9Case::DrawPrimitiveKind)),
        }
    }

    /// `count` 個の図形の頂点の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 並びなら三つずつ、帯と扇なら二つと一つずつ @kani(d3d9_vertex_counts)
    ///
    /// 篩型で絞らない: 個数はどの値でも (収まらなければ拒む)
    pub(super) const fn vertices(self, count: u32) -> Option<u32> {
        match self {
            Primitive::List => count.checked_mul(3),
            Primitive::Strip | Primitive::Fan => count.checked_add(2),
        }
    }

    /// `index` 番の三角形の、頂点の番号。
    ///
    /// # 契約
    /// - 後: 並びは続く三つずつ。帯は一つずつずらした三つで、奇数番は向きが揃うよう初めの二頂点を入れ替える。扇はどれも最初の頂点から始める @kani(d3d9_primitive_corners) @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (足りる頂点の番号かは [`triangles`] が見る)
    pub(super) const fn numbers(self, index: usize) -> [usize; 3] {
        let (next, last) = (index.saturating_add(1), index.saturating_add(2));
        match self {
            Primitive::List => {
                let first = index.saturating_mul(3);
                [first, first.saturating_add(1), first.saturating_add(2)]
            }
            Primitive::Strip if index.is_multiple_of(2) => [index, next, last],
            Primitive::Strip => [next, index, last],
            Primitive::Fan => [0, next, last],
        }
    }
}

/// 頂点の数 `count` を `kind` の並びで三角形に分けた、頂点の番号。
///
/// # 契約
/// - 後: 頂点の足りる限りの、描く順の三角形 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (足りなければ空)
fn triangles(kind: Primitive, count: usize) -> Vec<[usize; 3]> {
    let mut made = Vec::new();
    for index in 0..count {
        let chosen @ [_, _, last] = kind.numbers(index);
        if last >= count {
            break;
        }
        made.push(chosen);
    }
    made
}

/// 装置 `this` が今描けるか。
///
/// 実機 (guest/d3d9view.golden・guest/d3d9state.golden): 場面の外の描画は、装置が場面の中で一度も描いていない間だけ D3DERR_INVALIDCALL。
///
/// # 契約
/// - 拒む: 装置でないか、状態のブロックを記録していれば `End`
/// - 後: 場面の中か、場面の中で描いたことがあれば真で、場面の中なら描いたことを覚える @test(sake::guests d3d9view::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<bool, End>)]
pub(super) fn admitted(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<bool, End> {
    let state = &mut d3d.device_mut(api, this)?.state;
    if state.recording.is_some() {
        return Err(unsupported(api, D3d9Case::RecordingCall));
    }
    state.drew |= state.scene;
    Ok(state.drew)
}

/// 装置 `this` の描く先に、頂点の並び `vertices` (頂点一つは `stride` バイト) の `kind` を描く。
///
/// # 契約
/// - 拒む: 装置でないか、画素を測っていない状態・テクスチャ・頂点か、クエリが開いている間のアルファの試験なら `api` の `End`
/// - 後: 描く先の視野の中の覆った画素が、状態の描き方の色になり (塗るのは画素を読むとき)、開いている隠れた面のクエリは三角形ごとの覆う画素の数だけ増える @test(sake::guests d3d9query::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 動的なテクスチャを読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
/// - 順序: 全ての三角形の色を決めてから溜める
///
/// 篩型で絞らない: 引数はどの値でも (測っていない組は拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Primitive, &[u8], usize) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, kind: Primitive, vertices: &[u8], stride: usize) -> Result<(), End> {
    let device = ctx.dll().device(api, this)?;
    let pipeline = pipeline_of(&device.state, device.depth.is_some()).ok_or(unsupported(api, D3d9Case::DrawState))?;
    let (target, depth, bound, viewport) = (device.target, device.depth, device.state.bound(Key::Texture(0)), Viewport::of(&device.state)?);
    let vertex = Vertex::from_fvf(layout(&device.state)?.form()).filter(|vertex| stride >= vertex.bytes()).ok_or(unsupported(api, D3d9Case::DrawVertex))?;
    let corners: Option<Vec<Corner>> = vertices.chunks_exact(stride).map(|bytes| corner(bytes, vertex)).collect();
    let corners = corners.ok_or(unsupported(api, D3d9Case::DrawVertex))?;
    let triangles = triangles(kind, corners.len());
    let shape = ctx.dll().image(api, target)?.shape;
    if let Some(depth) = depth
        && !ctx.dll().image(api, depth)?.covers(shape)
    {
        return Err(unsupported(api, D3d9Case::DepthFit));
    }
    // アルファの無い描く先のアルファの試験は測っていない。
    if !matches!((shape.format, pipeline.floor), (X8R8G8B8, None) | (A8R8G8B8, _)) {
        return Err(unsupported(api, D3d9Case::DrawState));
    }
    // 左上から始まらない視野は、テクスチャの座標の端数を変える。その値は測っていない。
    if bound.is_some() && !viewport.cornered(shape) {
        return Err(unsupported(api, D3d9Case::DrawState));
    }
    if pipeline.floor.is_some() && !ctx.dll().device(api, this)?.counting.is_empty() {
        return Err(unsupported(api, D3d9Case::QueryAlphaTest));
    }
    let sheet = match bound {
        Some(texture) => {
            // 立方体と、SetLOD で一番大きい段を使わないテクスチャの画素は測っていない。
            let Texture { form, lod, .. } = ctx.dll().texture(api, texture)?;
            if *form != Form::Flat || *lod != 0 {
                return Err(unsupported(api, D3d9Case::DrawTexture));
            }
            let (shape, texels) = bound_texels(ctx, api, texture)?;
            Some(sampled(shape, texels, pipeline).ok_or(unsupported(api, D3d9Case::DrawTexture))?)
        }
        None => None,
    };
    let shades: Option<Vec<Shade>> = triangles.iter().map(|[a, b, c]| pipeline.shade(&[*corners.get(*a)?, *corners.get(*b)?, *corners.get(*c)?], sheet.as_ref())).collect();
    let shades = shades.ok_or(unsupported(api, D3d9Case::DrawVertex))?;
    let clip = viewport.drawn(shape);
    let counted = !ctx.dll().device(api, this)?.counting.is_empty();
    let Some(mut mesh) = Mesh::new(&corners, clip) else { return Ok(()) };
    let drawing = ctx.dll_mut().image_mut(api, target)?.pixels.host_mut().ok_or(state("描く先の画素がホストに無い"))?;
    let mut covered = 0u64;
    for (numbers, shade) in triangles.into_iter().zip(shades) {
        if let Some(triangle) = mesh.triangle(numbers, pipeline.back) {
            if counted {
                covered = covered.wrapping_add(triangle.pixels(clip));
            }
            drawing.add(Stroke::Triangle { triangle, shade, blend: pipeline.blend, floor: pipeline.floor, clip });
        }
    }
    for count in ctx.dll_mut().device_mut(api, this)?.counting.values_mut() {
        *count = count.wrapping_add(covered);
    }
    Ok(())
}

/// IDirect3DDevice9::DrawPrimitive。
///
/// # 契約
/// - 拒む: 装置でない、流れの無い、[`draw`] の拒む描き方、頂点バッファの外の頂点なら `End`
/// - 後: 個数 0 なら何もせず D3D_OK、[`admitted`] でなければ INVALIDCALL、他は `start` 番からの頂点で [`draw`] した D3D_OK @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いたことを覚えた後で止まる。頂点を読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_primitive(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, start, count): (ComObject, ValueType, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::DrawPrimitive";
    let [buffer, offset, stride] = first_stream(ctx.dll(), API, this.0)?;
    if count.0 == 0 {
        return Ok(Reply::Return(D3D_OK));
    }
    let kind = Primitive::from_word(API, kind.0)?;
    if !admitted(ctx.dll_mut(), API, this.0)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let Some(kind) = kind else {
        return Ok(Reply::Return(D3D_OK));
    };
    let outside = || unsupported(API, D3d9Case::DrawVertex);
    let vertices = kind.vertices(count.0).ok_or_else(outside)?;
    if buffer == 0 {
        return Err(outside());
    }
    let buffer = ctx.dll().vertex_buffer(API, buffer)?;
    let first = start.0.checked_mul(stride).and_then(|skip| skip.checked_add(offset));
    let bytes = vertices.checked_mul(stride);
    let (Some(first), Some(bytes)) = (first, bytes) else {
        return Err(outside());
    };
    if first.checked_add(bytes).is_none_or(|end| end > buffer.length) {
        return Err(outside());
    }
    let from = Va::new(buffer.base.get().checked_add(first).ok_or(state("頂点の番地"))?);
    let bytes = abi::read_vec(ctx.process(), ctx.env(), from, host_len(bytes)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
    draw(ctx, API, this.0, kind, &bytes, host_len(stride))?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の頂点の流れの 0 番の、頂点バッファ (無ければ 0)・始まり・頂点一つのバイト数。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 最後に据えた流れ @test(sake::guests d3d9draw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn first_stream(d3d: &D3d9, api: &'static str, this: u32) -> Result<[u32; 3], End> {
    d3d.device(api, this)?.state.words(Key::Stream(0)).ok_or(state("三語でない頂点の流れ"))
}

/// 装置 `this` の頂点の流れの 0 番を外す。
///
/// # 契約
/// - 拒む: 装置でないか、前の頂点バッファを消せなければ `End`
/// - 後: 流れの元が無い。前に据えていた参照の無い頂点バッファは消える @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で前の頂点バッファを消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
pub(super) fn unbind_stream(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    set_value(ctx, api, this, Key::Stream(0), [0; 3].as_slice().into())
}

/// IDirect3DDevice9::DrawPrimitiveUP — ゲストのメモリの頂点で描く。
///
/// # 契約
/// - 拒む: 装置でない、個数も頂点一つのバイト数も 0、[`draw`] の拒む描き方、読めない頂点なら `End`
/// - 後: [`admitted`] でなければ INVALIDCALL で何も変わらず、頂点一つが 0 バイトなら INVALIDCALL で流れの始まりと頂点一つのバイト数が 0 になり、他は `vertices` からの頂点で [`draw`] した (個数 0 なら何も描かない) D3D_OK で、頂点の流れの 0 番は無くなる @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた後で、前の流れの頂点バッファを消す途中で止まる
/// - 順序: 描いてから頂点の流れを外す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_primitive_up(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, count, vertices, stride): (ComObject, ValueType, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::DrawPrimitiveUP";
    let [buffer, ..] = first_stream(ctx.dll(), API, this.0)?;
    if (count.0, stride.0) == (0, 0) {
        return Err(unsupported(API, D3d9Case::DrawVertex));
    }
    if count.0 == 0 {
        unbind_stream(ctx, API, this.0)?;
        return Ok(Reply::Return(D3D_OK));
    }
    let kind = Primitive::from_word(API, kind.0)?;
    if !admitted(ctx.dll_mut(), API, this.0)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if stride.0 == 0 {
        // 実機 (guest/d3d9copy.golden) は頂点バッファを据えたまま、始まりと頂点一つのバイト数を 0 にする。
        set_value(ctx, API, this.0, Key::Stream(0), [buffer, 0, 0].as_slice().into())?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    if let Some(kind) = kind {
        let bytes = kind.vertices(count.0).and_then(|corners| corners.checked_mul(stride.0)).ok_or(unsupported(API, D3d9Case::DrawVertex))?;
        let bytes = abi::read_vec(ctx.process(), ctx.env(), vertices, host_len(bytes)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
        draw(ctx, API, this.0, kind, &bytes, host_len(stride.0))?;
    }
    unbind_stream(ctx, API, this.0)?;
    Ok(Reply::Return(D3D_OK))
}
