//! インデックスで頂点を選ぶ描画: DrawIndexedPrimitive・DrawIndexedPrimitiveUP。
//!
//! 実機 (guest/d3d9copy.golden): 最小の番号と頂点の数の引数は使われない。DrawIndexedPrimitiveUP は描いた後、頂点の流れの 0 番と
//! インデックスのバッファを外す。

use sake_core::end::Broken;
use sake_raster::shading::indices::Width;
use sake_winapi::args::{ComObject, D3dFormat, DataLength, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Vertices, admitted, bytes_at, draw, first_stream, missed, primitive, set_stream};
use crate::common::indices;
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::buffers::{index_of, vertex_of};
use crate::d3d9::calling::{Calling, device, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::draw::Primitive;
use crate::d3d9::indices::{Chosen, Source};
use crate::d3d9::setting::set_value;
use crate::d3d9::state::Key;
use crate::d3d9::window::{Held, Run};

/// E_FAIL。
const FAIL: u32 = 0x8000_4005;

/// インデックスのバイト列の在りか。
#[derive(Clone, Copy, Debug)]
struct Indices {
    /// 始まりの番地。
    from: Va,
    /// 一つの幅。
    width: Width,
    /// 足す番号。
    base: i32,
}

/// インデックス `indices` の選ぶ頂点 `vertices` で、`kind` の図形を `count` 個描く。
fn draw_chosen(state: &mut Calling<'_>, this: u32, (kind, count): (Primitive, u32), indices: Indices, vertices: Source) -> Result<(), Halt> {
    let outside = || refused(D3d9Case::DrawVertex);
    let corners = kind.vertices(count).ok_or_else(outside)?;
    let length = Run { offset: 0, start: 0, count: corners, stride: indices.width.bytes() }.bytes().ok_or_else(outside)?;
    let bytes = bytes_at(state, indices.from, length)?;
    if bytes.is_empty() {
        return Ok(());
    }
    let chosen = Chosen::new(&bytes, indices.width, indices.base).ok_or_else(outside)?;
    // 使う番号の範囲を一度に読み、使う頂点を一つずつ取り出す。
    let window = chosen.window(vertices).map_err(|miss| missed(miss, "頂点の番地"))?;
    let pool = bytes_at(state, Va::new(window.from), window.bytes)?;
    let shared = chosen.shared(&pool, vertices.stride).ok_or(Halt::Broken(Broken::State("読んだ範囲の頂点")))?;
    draw(state, this, kind, Vertices { bytes: &shared.vertices, stride: vertices.stride, order: Some(&shared.order) })
}

/// IDirect3DDevice9::DrawIndexedPrimitive の引数。
type Args = (ComObject, ValueType, Index, Index, DataLength, Index, DataLength);

/// IDirect3DDevice9::DrawIndexedPrimitive。
///
/// # 契約
/// - 拒む: 装置でない、点か線の図形、流れの無い、バッファの外のインデックスか頂点、拒む描き方なら止まる
/// - 後: インデックスのバッファが無いか描けなければ INVALIDCALL、個数 0 と使われない図形は何も描かず D3D_OK、他は `start` 番からのインデックスに `base` を足した番号の頂点で描いた D3D_OK @test(super::tests::nothing_is_drawn_without_work) @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 失敗: 変えうる objects — 描いたことを覚えた後で止まる
pub fn draw_indexed_primitive(mut state: Calling<'_>, (this, kind, base, _least, _count, start, count): Args) -> Result<Answer, Halt> {
    let [vertices, offset, stride] = first_stream(state.objects, this.0)?;
    let Some(bound) = device(state.objects, this.0)?.state.bound(Key::Indices) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if !admitted(state.objects, this.0)? {
        return Ok(Answer::new(INVALIDCALL));
    }
    if count.0 == 0 {
        return Ok(Answer::new(D3D_OK));
    }
    let Some(kind) = primitive(kind.0)? else {
        return Ok(Answer::new(D3D_OK));
    };
    let outside = || refused(D3d9Case::DrawVertex);
    let found = index_of(state.objects, bound)?;
    let width = indices::width(found.form).ok_or(Halt::Broken(Broken::State("インデックスのバッファの形式")))?;
    let corners = kind.vertices(count.0).ok_or_else(outside)?;
    let run = Run { offset: 0, start: start.0, count: corners, stride: width.bytes() };
    let window = Held { base: found.base.get(), length: found.length }.window(run).map_err(|miss| missed(miss, "インデックスの番地"))?;
    let indices = Indices { from: Va::new(window.from), width, base: base.0.cast_signed() };
    if vertices == 0 {
        return Err(outside());
    }
    let found = vertex_of(state.objects, vertices)?;
    let rest = Held { base: found.base.get(), length: found.length }.after(offset).map_err(|miss| missed(miss, "頂点の番地"))?;
    draw_chosen(&mut state, this.0, (kind, count.0), indices, Source { from: rest.from, stride, room: Some(rest.bytes) })?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::DrawIndexedPrimitiveUP — ゲストのメモリのインデックスと頂点で描く。
pub struct DrawIndexedUp;

impl Reclaiming for DrawIndexedUp {
    type Args = (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength);
    type State<'a> = Calling<'a>;

    /// # 契約
    /// - 拒む: 装置でない、点か線の図形、読めないインデックスか頂点、拒む描き方なら止まる
    /// - 後: 頂点一つが 0 バイトなら INVALIDCALL、次にインデックスでない形式なら E_FAIL で、どちらも何も変わらない。他は頂点の流れの 0 番とインデックスのバッファが無くなり、描けなければ何も描かず INVALIDCALL、描ければインデックスの選ぶ頂点で描いた (個数 0 と使われない図形は何も描かない) D3D_OK @test(super::tests::drawing_from_memory_unbinds_the_stream) @test(sake::guests d3d9copy::the_default_host_matches_windows)
    /// - 順序: 描いてからバッファを外す
    fn run(mut state: Calling<'_>, (this, kind, _least, _vertices, count, indices, format, vertices, stride): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        device(state.objects, this.0)?;
        if stride.0 == 0 {
            return Ok((INVALIDCALL, Cleanup::default()));
        }
        let Some(width) = indices::width(format.0) else {
            return Ok((FAIL, Cleanup::default()));
        };
        let admitted = admitted(state.objects, this.0)?;
        if admitted && count.0 != 0 && let Some(kind) = primitive(kind.0)? {
            draw_chosen(&mut state, this.0, (kind, count.0), Indices { from: indices, width, base: 0 }, Source { from: vertices.get(), stride: stride.0, room: None })?;
        }
        let mut cleanup = set_stream(state.objects, this.0, [0; 3])?;
        cleanup.append(set_value(state.objects, this.0, Key::Indices, 0.into())?);
        Ok((if admitted { D3D_OK } else { INVALIDCALL }, cleanup))
    }
}
