//! IDirect3DDevice9::DrawPrimitive と DrawPrimitiveUP: 頂点とテクスチャを読み、[`Plan`] の組んだ命令を描く先の面に溜める。
//!
//! 実機 (guest/d3d9draw.golden、guest/d3d9coord.golden、guest/d3d9state.golden、guest/d3d9frame.golden): 場面の中で一度描いた後は場面の外でも描き、個数 0 は何もせず D3D_OK。

use sake::win::args::{ComObject, DataLength, Index, ValueType};
use std::rc::Rc;

use super::copy::texels;
use super::image::{Extent, POOL_MANAGED, Shape, Spot};
use super::state::{Key, set_value};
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
use sake::win::state;
use sake_d3d9_core::d3d9::draw::{Covering, Drawn, Plan, Primitive, Refusal, Scene};
use sake_d3d9_core::d3d9::tally::Samples;
use sake_d3d9_core::d3d9::window::{Held, Miss, Run};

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
    d3d.device_mut(api, this)?.state.admit().ok_or(unsupported(api, D3d9Case::RecordingCall))
}

/// 描かない理由 `refusal` の `End`。
fn refused(api: &'static str, refusal: Refusal) -> End {
    let case = match refusal {
        Refusal::Primitive => D3d9Case::DrawPrimitiveKind,
        Refusal::State => D3d9Case::DrawState,
        Refusal::Vertex => D3d9Case::DrawVertex,
        Refusal::Texture => D3d9Case::DrawTexture,
        Refusal::Depth => D3d9Case::DepthFit,
        Refusal::CountedAlphaTest => D3d9Case::QueryAlphaTest,
        Refusal::Broken => return state("頂点の並びか視野でない語"),
    };
    unsupported(api, case)
}

/// D3DPRIMITIVETYPE の語 `kind` の並び ([`Primitive::from_word`])。
pub(super) fn primitive(api: &'static str, kind: u32) -> Result<Option<Primitive>, End> {
    Primitive::from_word(kind).map_err(|refusal| refused(api, refusal))
}

/// 装置 `this` の描く先に、頂点の並び `vertices` (頂点一つは `stride` バイト) の `kind` を描く。`order` があれば並びの順はその番号の頂点で、同じ番号は
/// 分け持つ ([`Plan::indexed`])。
///
/// # 契約
/// - 拒む: 装置でないか、[`Plan`] の拒む描き方なら `api` の `End`
/// - 後: 描く先の視野の中の覆った画素が、状態の描き方の色になり (塗るのは画素を読むとき)、開いている隠れた面のクエリは三角形ごとの覆う画素の数だけ増える @test(sake::guests d3d9query::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 動的なテクスチャを読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
/// - 順序: 全ての三角形の色を決めてから溜める
///
/// 篩型で絞らない: 引数はどの値でも (測っていない組は拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Primitive, &[u8], usize, Option<&[usize]>) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, kind: Primitive, vertices: &[u8], stride: usize, order: Option<&[usize]>) -> Result<(), End> {
    let refused = |refusal| refused(api, refusal);
    let device = ctx.dll().device(api, this)?;
    let (target, bound) = (device.target, device.state.bound(Key::Texture(0)));
    let shape = ctx.dll().image(api, target)?.shape;
    let depth = match device.depth {
        None => Covering::Absent,
        Some(depth) if ctx.dll().image(api, depth)?.covers(shape) => Covering::Whole,
        Some(_) => Covering::Short,
    };
    let counted = !device.counting.is_empty();
    let plan = Plan::new(Scene { state: &device.state, target: shape, depth, counted }, kind, vertices, stride).map_err(refused)?;
    let plan = match order {
        Some(order) => plan.indexed(kind, order),
        None => plan,
    };
    let texture = match bound {
        Some(texture) => {
            // 立方体と、SetLOD で一番大きい段を使わないテクスチャの画素は測っていない。
            let Texture { form, lod, .. } = ctx.dll().texture(api, texture)?;
            if *form != Form::Flat || *lod != 0 {
                return Err(unsupported(api, D3d9Case::DrawTexture));
            }
            Some(bound_texels(ctx, api, texture)?)
        }
        None => None,
    };
    let Drawn { strokes, covered } = plan.strokes(texture).map_err(refused)?;
    let drawing = ctx.dll_mut().image_mut(api, target)?.pixels.host_mut().ok_or(state("描く先の画素がホストに無い"))?;
    for stroke in strokes {
        drawing.add(stroke);
    }
    for count in ctx.dll_mut().device_mut(api, this)?.counting.values_mut() {
        *count = Samples { so_far: *count, covered }.total();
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
    let kind = primitive(API, kind.0)?;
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
    let run = Run { offset, start: start.0, count: vertices, stride };
    let window = Held { base: buffer.base.get(), length: buffer.length }.window(run).map_err(|miss| missed(API, miss, "頂点の番地"))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(window.from), host_len(window.bytes)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
    draw(ctx, API, this.0, kind, &bytes, host_len(stride), None)?;
    Ok(Reply::Return(D3D_OK))
}

/// バッファの中の読む範囲が無いときの `api` の終わり。番地が収まらないのは在りえない状態で、`address` が何の番地か。
pub(super) fn missed(api: &'static str, miss: Miss, address: &'static str) -> End {
    match miss {
        Miss::Outside => unsupported(api, D3d9Case::DrawVertex),
        Miss::Address => state(address),
    }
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
    let kind = primitive(API, kind.0)?;
    if !admitted(ctx.dll_mut(), API, this.0)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if stride.0 == 0 {
        // 実機 (guest/d3d9copy.golden) は頂点バッファを据えたまま、始まりと頂点一つのバイト数を 0 にする。
        set_value(ctx, API, this.0, Key::Stream(0), [buffer, 0, 0].as_slice().into())?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    if let Some(kind) = kind {
        let bytes = kind.vertices(count.0).and_then(|corners| Run { offset: 0, start: 0, count: corners, stride: stride.0 }.bytes()).ok_or(unsupported(API, D3d9Case::DrawVertex))?;
        let bytes = abi::read_vec(ctx.process(), ctx.env(), vertices, host_len(bytes)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
        draw(ctx, API, this.0, kind, &bytes, host_len(stride.0), None)?;
    }
    unbind_stream(ctx, API, this.0)?;
    Ok(Reply::Return(D3D_OK))
}
