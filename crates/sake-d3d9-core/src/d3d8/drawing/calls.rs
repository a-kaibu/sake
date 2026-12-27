//! 四つの Draw の呼び出し。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, D3dFormat, DataLength, Index, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::memory::read;
use super::{Drawn, Stream, Streams, draw_stream, halted, outside, planned, sight};
use crate::common::indices::width;
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::D3D_OK;
use crate::common::table::Table;
use crate::d3d8::address::{Past, rebase};
use crate::d3d8::bound::set_value;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::draw::{Indices, Plan, index_range, is_skipped};
use crate::d3d8::resource::Resourcing;
use crate::d3d8::state::Key;

/// 据えた流れの描画: 描くものがあれば、`order` の決めた番号の頂点を描く。`order` が `None` なら描かない。
fn draw_bound<K: Drawn>(state: Resourcing<'_, K>, this: ComObject, what: (u32, u32), order: impl FnOnce(&Table<K>, &mut Guest<'_>, Plan) -> Result<Option<Vec<u32>>, Halt>) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let Some(planned) = planned(objects, this.0, what)? else {
        return Ok(Answer::new(D3D_OK));
    };
    let Some(order) = order(objects, &mut guest, planned.0)? else {
        return Ok(Answer::new(D3D_OK));
    };
    Ok(Answer::new(draw_stream(objects, &mut guest, this.0, planned, Streams::Bound, &order)?))
}

/// IDirect3DDevice8::DrawPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、拒む描画なら止まる
/// - 後: 流れ 0 の `start` 番からの頂点を描いて D3D_OK。描くものが無くても D3D_OK @test(super::tests::nothing_to_draw_is_not_planned) @test(sake::guests d3d8draw::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn draw_primitive<K: Drawn>(state: Resourcing<'_, K>, (this, kind, start, count): (ComObject, ValueType, Index, DataLength)) -> Result<Answer, Halt> {
    draw_bound(state, this, (kind.0, count.0), |_, _, plan| plan.run(start.0).map(Some).map_err(halted))
}

/// IDirect3DDevice8::DrawIndexedPrimitive。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、番号のバッファを据えていないか、番号がその外か、拒む描画なら止まる
/// - 後: 番号のバッファの `start` 番からの番号に、SetIndices の足す番号を足した頂点を描いて D3D_OK。描くものが無いか、頂点を CPU で処理する装置で頂点の数 `used` が 0 なら、何も描かず D3D_OK @test(super::tests::nothing_to_draw_is_not_planned) @test(sake::guests d3d8draw::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn draw_indexed_primitive<K: Drawn>(state: Resourcing<'_, K>, (this, kind, _least, used, start, count): (ComObject, ValueType, Index, DataLength, Index, DataLength)) -> Result<Answer, Halt> {
    draw_bound(state, this, (kind.0, count.0), |objects, guest, plan| {
        let device = sight(objects, this.0)?.state;
        if is_skipped(device, used.0) {
            return Ok(None);
        }
        let (indices, base) = (device.word(Key::Indices, 0), device.word(Key::Indices, 1));
        if indices == 0 {
            return Err(outside());
        }
        let buffer = objects.get(&indices).and_then(|object| object.kind.buffer()).ok_or(Halt::Refused(D3d8Case::NotDirect3dObject.into()))?;
        let (from, length, format) = (buffer.base.get(), buffer.length, buffer.form);
        let width = width(format).ok_or_else(outside)?;
        let (skip, len) = index_range(width, Indices { start: start.0, count: plan.vertices(), length }).map_err(halted)?;
        let mut order = width.numbers(&read(guest, Past { base: from, skip }.checked().ok_or_else(outside)?, len)?);
        rebase(&mut order, base);
        Ok(Some(order))
    })
}

/// ゲストのメモリの頂点と番号。
#[derive(Clone, Copy)]
struct Given {
    this: u32,
    kind: u32,
    count: u32,
    from: u32,
    stride: u32,
}

/// UP の描画の後で、状態 `keys` を外して返すもの。
fn unbound<K: Drawn>(objects: &mut Table<K>, this: ComObject, keys: &[Key]) -> Result<Cleanup<Va>, Halt> {
    let mut freed = Cleanup::default();
    for key in keys {
        freed.append(set_value(objects, this, *key, vec![0, 0])?);
    }
    Ok(freed)
}

/// ゲストのメモリの頂点を描く。`order` は描く番号を決める。
fn draw_user<K: Drawn>(objects: &mut Table<K>, guest: &mut Guest<'_>, Given { this, kind, count, from, stride }: Given, indices: Option<(u32, u32)>) -> Result<u32, Halt> {
    let Some(planned) = planned(objects, this, (kind, count))? else { return Ok(D3D_OK) };
    if from == 0 || indices.is_some_and(|(at, _)| at == 0) {
        return Err(outside());
    }
    let order = match indices {
        None => (0..planned.0.vertices()).collect(),
        Some((at, format)) => {
            let width = width(format).ok_or_else(outside)?;
            let (_, len) = index_range(width, Indices { start: 0, count: planned.0.vertices(), length: u32::MAX }).map_err(halted)?;
            width.numbers(&read(guest, at, len)?)
        }
    };
    draw_stream(objects, guest, this, planned, Streams::User(Stream { base: from, stride, length: None }), &order)
}

/// IDirect3DDevice8::DrawPrimitiveUP。
pub struct DrawUp<K>(PhantomData<K>);

impl<K: Drawn + 'static> Reclaiming for DrawUp<K> {
    type Args = (ComObject, ValueType, DataLength, Va, DataLength);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::DrawPrimitiveUP。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でないか、頂点の番地が 0 か、拒む描画なら止まる
    /// - 後: ゲストのメモリの `from` から `stride` バイトおきの頂点を描き、流れ 0 を外して D3D_OK。描くものが無くても流れは外れる @test(super::tests::a_user_draw_unbinds_the_stream) @test(sake::guests d3d8draw::the_default_host_matches_windows)
    fn run(state: Resourcing<'_, K>, (this, kind, count, from, stride): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Resourcing { objects, mut guest } = state;
        sight(objects, this.0)?;
        let given = Given { this: this.0, kind: kind.0, count: count.0, from: from.get(), stride: stride.0 };
        let answer = draw_user(objects, &mut guest, given, None)?;
        Ok((answer, unbound(objects, this, &[Key::Stream(0)])?))
    }
}

/// IDirect3DDevice8::DrawIndexedPrimitiveUP。
pub struct DrawIndexedUp<K>(PhantomData<K>);

impl<K: Drawn + 'static> Reclaiming for DrawIndexedUp<K> {
    type Args = (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::DrawIndexedPrimitiveUP。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でないか、頂点か番号の番地が 0 か、番号でない形式か、拒む描画なら止まる
    /// - 後: ゲストのメモリの頂点と番号で描き、流れ 0 と番号のバッファを外して D3D_OK。描くものが無いか、頂点を CPU で処理する装置で頂点の数 `used` が 0 なら描かない @test(super::tests::a_user_draw_unbinds_the_stream) @test(sake::guests d3d8draw::the_default_host_matches_windows)
    fn run(state: Resourcing<'_, K>, (this, kind, _least, used, count, indices, format, from, stride): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Resourcing { objects, mut guest } = state;
        let skipped = is_skipped(sight(objects, this.0)?.state, used.0);
        let given = Given { this: this.0, kind: kind.0, count: count.0, from: from.get(), stride: stride.0 };
        let answer = if skipped { D3D_OK } else { draw_user(objects, &mut guest, given, Some((indices.get(), format.0)))? };
        Ok((answer, unbound(objects, this, &[Key::Stream(0), Key::Indices])?))
    }
}
