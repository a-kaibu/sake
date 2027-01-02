//! IDirect3DDevice9::DrawPrimitive と DrawPrimitiveUP: 頂点とテクスチャを読み、[`Plan`] の組んだ命令を描く先の面に溜める。
//!
//! 実機 (guest/d3d9draw.golden、guest/d3d9coord.golden、guest/d3d9state.golden、guest/d3d9frame.golden、guest/d3d9view.golden):
//! 場面の中で一度描いた後は場面の外でも描き、個数 0 は何もせず D3D_OK。場面の外の描画は、装置が場面の中で一度も描いていない間だけ
//! D3DERR_INVALIDCALL。

use smallvec::SmallVec;
use std::rc::Rc;

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Covering, Drawn, Plan, Primitive, Refusal, Scene};
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::blit::texels;
use crate::d3d9::blit::textures::refresh;
use crate::d3d9::buffers::vertex_of;
use crate::d3d9::calling::{Calling, device, device_mut, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::image::POOL_MANAGED;
use crate::d3d9::locking::spot::Spot;
use crate::d3d9::lookup::{image, texture};
use crate::d3d9::object::{Kind, Private};
use crate::d3d9::setting::set_value;
use crate::d3d9::state::Key;
use crate::d3d9::surface::Shape;
use crate::d3d9::tally::Samples;
use crate::d3d9::texture::{Form, Place, Texture};
use crate::d3d9::window::{Held, Miss, Run};

pub mod indexed;
#[cfg(test)]
mod tests;

/// 描かない理由 `refusal` の止まり方。
fn refused_draw(refusal: Refusal) -> Halt {
    refused(match refusal {
        Refusal::Primitive => D3d9Case::DrawPrimitiveKind,
        Refusal::State => D3d9Case::DrawState,
        Refusal::Vertex => D3d9Case::DrawVertex,
        Refusal::Texture => D3d9Case::DrawTexture,
        Refusal::Depth => D3d9Case::DepthFit,
        Refusal::CountedAlphaTest => D3d9Case::QueryAlphaTest,
        Refusal::Broken => return Halt::Broken(Broken::State("頂点の並びか視野でない語")),
    })
}

/// D3DPRIMITIVETYPE の語 `kind` の並び ([`Primitive::from_word`])。
fn primitive(kind: u32) -> Result<Option<Primitive>, Halt> {
    Primitive::from_word(kind).map_err(refused_draw)
}

/// バッファの中の読む範囲が無いときの止まり方。番地が収まらないのは在りえない状態で、`address` が何の番地か。
fn missed(miss: Miss, address: &'static str) -> Halt {
    match miss {
        Miss::Outside => refused(D3d9Case::DrawVertex),
        Miss::Address => Halt::Broken(Broken::State(address)),
    }
}

/// 装置 `this` が今描けるか。場面の中なら描いたことを覚える。
fn admitted(objects: &mut Table<Kind, Private>, this: u32) -> Result<bool, Halt> {
    device_mut(objects, this)?.state.admit().ok_or_else(|| refused(D3d9Case::RecordingCall))
}

/// 装置 `this` の頂点の流れの 0 番の、頂点バッファ (無ければ 0)・始まり・頂点一つのバイト数。
fn first_stream(objects: &Table<Kind, Private>, this: u32) -> Result<[u32; 3], Halt> {
    device(objects, this)?.state.words(Key::Stream(0)).ok_or(Halt::Broken(Broken::State("三語でない頂点の流れ")))
}

/// 装置 `this` の頂点の流れの 0 番を `words` にする。
fn set_stream(objects: &mut Table<Kind, Private>, this: u32, words: [u32; 3]) -> Result<Cleanup<Va>, Halt> {
    set_value(objects, this, Key::Stream(0), words.as_slice().into())
}

/// 頂点のバイト。三角形いくつかの分までは確保しない。
type Bytes = SmallVec<[u8; 256]>;

/// ゲストのメモリの `at` から `len` バイト。
fn bytes_at(state: &mut Calling<'_>, at: Va, len: u32) -> Result<Bytes, Halt> {
    let unreadable = |_| refused(D3d9Case::UnreadableArgs);
    let len = host_len(len);
    let mut bytes = Bytes::new();
    if len > bytes.inline_size() {
        // 大きな長さは、読めると分かった分だけ確保する読み方で読む。
        return state.guest.read_vec(at, len).map(Bytes::from_vec).map_err(unreadable);
    }
    bytes.resize(len, 0);
    state.guest.read_into(at, &mut bytes).map_err(unreadable)?;
    Ok(bytes)
}

/// 据えたテクスチャ `this` の今の画素と形。MANAGED なら装置の写しを書き換えた所だけ合わせ ([`refresh`])、他は [`texels`]。
fn bound_texels(state: &mut Calling<'_>, this: u32) -> Result<(Shape, Rc<Vec<u8>>), Halt> {
    let spot = Spot::Level(this, Place::FIRST);
    let level = spot.image(state.objects)?;
    let shape = level.shape;
    if shape.pool != POOL_MANAGED || !level.idle() {
        let in_memory = level.memory().is_some();
        let calling = Calling { objects: &mut *state.objects, guest: state.guest.reborrow() };
        let (shape, pixels) = texels(calling, spot, D3d9Case::DrawTexture)?;
        // ホストに置いた画素はもう 32 ビットの色。
        let pixels = if in_memory { shape.expanded(pixels).ok_or(Halt::Broken(Broken::State("面のバイト数")))? } else { pixels };
        return Ok((shape, pixels));
    }
    refresh(Calling { objects: &mut *state.objects, guest: state.guest.reborrow() }, this)?;
    Ok((shape, Rc::clone(&texture(state.objects, this)?.shown)))
}

/// 頂点の並びとその読み方。
struct Vertices<'a> {
    /// 頂点のバイト。
    bytes: &'a [u8],
    /// 頂点一つのバイト数。
    stride: u32,
    /// 並びの順の頂点の番号。無ければ頂点の順。
    order: Option<&'a [usize]>,
}

/// 装置 `this` の描く先に `kind` の図形を描く。`order` の同じ番号は分け持つ ([`Plan::indexed`])。
fn draw(state: &mut Calling<'_>, this: u32, kind: Primitive, Vertices { bytes, stride, order }: Vertices<'_>) -> Result<(), Halt> {
    let found = device(state.objects, this)?;
    let (target, bound) = (found.target, found.state.bound(Key::Texture(0)));
    let shape = image(state.objects, target)?.shape;
    let depth = match found.depth {
        None => Covering::Absent,
        Some(depth) if image(state.objects, depth)?.covers(shape) => Covering::Whole,
        Some(_) => Covering::Short,
    };
    let counted = !found.counting.is_empty();
    let plan = Plan::new(Scene { state: &found.state, target: shape, depth, counted }, kind, bytes, host_len(stride)).map_err(refused_draw)?;
    let plan = match order {
        Some(order) => plan.indexed(kind, order),
        None => plan,
    };
    let sheet = match bound {
        Some(bound) => {
            // 立方体と、SetLOD で一番大きい段を使わないテクスチャの画素は測っていない。
            let Texture { form, lod, .. } = texture(state.objects, bound)?;
            if *form != Form::Flat || *lod != 0 {
                return Err(refused(D3d9Case::DrawTexture));
            }
            Some(bound_texels(state, bound)?)
        }
        None => None,
    };
    let Drawn { strokes, covered } = plan.strokes(sheet).map_err(refused_draw)?;
    let drawing = target_drawing(state.objects, target)?;
    for stroke in strokes {
        drawing.add(stroke);
    }
    for count in device_mut(state.objects, this)?.counting.values_mut() {
        *count = Samples { so_far: *count, covered }.total();
    }
    Ok(())
}

/// 描く先の面 `target` の溜める命令。
fn target_drawing(objects: &mut Table<Kind, Private>, target: u32) -> Result<&mut sake_raster::drawing::Drawing, Halt> {
    Spot::Surface(target).image_mut(objects)?.pixels.host_mut().ok_or(Halt::Broken(Broken::State("描く先の画素がホストに無い")))
}

/// IDirect3DDevice9::DrawPrimitive。
///
/// # 契約
/// - 拒む: 装置でない、流れの無い、拒む描き方、頂点バッファの外の頂点なら止まる
/// - 後: 個数 0 なら何もせず D3D_OK、描けなければ INVALIDCALL、他は `start` 番からの頂点で描いた D3D_OK @test(tests::nothing_is_drawn_without_work) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 失敗: 変えうる objects — 描いたことを覚えた後で止まる
pub fn draw_primitive(mut state: Calling<'_>, (this, kind, start, count): (ComObject, ValueType, Index, DataLength)) -> Result<Answer, Halt> {
    let [buffer, offset, stride] = first_stream(state.objects, this.0)?;
    if count.0 == 0 {
        return Ok(Answer::new(D3D_OK));
    }
    let kind = primitive(kind.0)?;
    if !admitted(state.objects, this.0)? {
        return Ok(Answer::new(INVALIDCALL));
    }
    let Some(kind) = kind else {
        return Ok(Answer::new(D3D_OK));
    };
    let outside = || refused(D3d9Case::DrawVertex);
    let corners = kind.vertices(count.0).ok_or_else(outside)?;
    if buffer == 0 {
        return Err(outside());
    }
    let found = vertex_of(state.objects, buffer)?;
    let run = Run { offset, start: start.0, count: corners, stride };
    let window = Held { base: found.base.get(), length: found.length }.window(run).map_err(|miss| missed(miss, "頂点の番地"))?;
    let bytes = bytes_at(&mut state, Va::new(window.from), window.bytes)?;
    draw(&mut state, this.0, kind, Vertices { bytes: &bytes, stride, order: None })?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::DrawPrimitiveUP — ゲストのメモリの頂点で描く。
pub struct DrawUp;

impl Reclaiming for DrawUp {
    type Args = (ComObject, ValueType, DataLength, Va, DataLength);
    type State<'a> = Calling<'a>;

    /// # 契約
    /// - 拒む: 装置でない、個数も頂点一つのバイト数も 0、拒む描き方、読めない頂点なら止まる
    /// - 後: 描けなければ INVALIDCALL で何も変わらず、頂点一つが 0 バイトなら INVALIDCALL で流れの始まりと頂点一つのバイト数が 0 になり、他は `vertices` からの頂点で描いた (個数 0 なら何も描かない) D3D_OK で、頂点の流れの 0 番は無くなる @test(tests::drawing_from_memory_unbinds_the_stream) @test(sake::guests d3d9frame::the_default_host_matches_windows)
    /// - 順序: 描いてから頂点の流れを外す
    fn run(mut state: Calling<'_>, (this, kind, count, vertices, stride): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let [buffer, ..] = first_stream(state.objects, this.0)?;
        if (count.0, stride.0) == (0, 0) {
            return Err(refused(D3d9Case::DrawVertex));
        }
        if count.0 == 0 {
            return Ok((D3D_OK, set_stream(state.objects, this.0, [0; 3])?));
        }
        let kind = primitive(kind.0)?;
        if !admitted(state.objects, this.0)? {
            return Ok((INVALIDCALL, Cleanup::default()));
        }
        if stride.0 == 0 {
            // 実機 (guest/d3d9copy.golden) は頂点バッファを据えたまま、始まりと頂点一つのバイト数を 0 にする。
            return Ok((INVALIDCALL, set_stream(state.objects, this.0, [buffer, 0, 0])?));
        }
        if let Some(kind) = kind {
            let length = kind.vertices(count.0).and_then(|corners| Run { offset: 0, start: 0, count: corners, stride: stride.0 }.bytes()).ok_or_else(|| refused(D3d9Case::DrawVertex))?;
            let bytes = bytes_at(&mut state, vertices, length)?;
            draw(&mut state, this.0, kind, Vertices { bytes: &bytes, stride: stride.0, order: None })?;
        }
        Ok((D3D_OK, set_stream(state.objects, this.0, [0; 3])?))
    }
}
