//! 参照を増やすことと、装置の持つ物と作り方を返す方法、描き始めと描き終わり。
//!
//! 実機 (guest/d3d8init.golden・d3d8state.golden): 返すオブジェクトは参照が一つ増える。描いている間の BeginScene と、描いていないときの
//! EndScene は D3DERR_INVALIDCALL。

use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::adapter::Tables;
use crate::common::queries::DeviceType;
use super::cases::D3d8Case;
use super::fixed::{Deviced, device};
use super::resource::{Resourcing, stopped};
use super::state::{Key, STAGE_COUNT, STREAMS};
use super::words::write_words;
use crate::common::lives::retain;
use crate::common::table::{Counting, Table};
use crate::common::{D3D_OK, INVALIDCALL, NOTFOUND};

#[cfg(test)]
mod tests;

/// 装置の作り方と画面を尋ねる方法の借りる状態。
pub struct Queried<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// アダプターの表。
    pub tables: &'a Tables,
    /// 今の表示の形 (幅、高さ、周波数、形式)。
    pub shown: [u32; 4],
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 番号 `index` が `count` より小さいことを確かめる。
///
/// # 契約
/// - 後: `index` が `count` 未満なら真 @test(tests::numbers_stay_below_the_count)
#[must_use]
pub const fn within(index: Index, count: u32) -> bool {
    index.0 < count
}

/// [`within`] でなければ止まる。
fn counted(index: Index, count: u32) -> Result<(), Halt> {
    if within(index, count) { Ok(()) } else { Err(refused(D3d8Case::StateNumber)) }
}

/// オブジェクト `object` の参照を増やして、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けなければ止まる
/// - 後: 参照が一つ増え、番地を書いて D3D_OK @test(tests::a_held_object_is_counted)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub(super) fn give<K: Counting<Vec<u8>>>(objects: &mut Table<K>, guest: &mut Guest<'_>, object: u32, out: Va) -> Result<Answer, Halt> {
    retain(objects, object).map_err(stopped)?;
    write_words(guest, out, &[object])?;
    Ok(Answer::new(D3D_OK))
}

/// 装置に据えた物 `object` を、参照を増やして `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ止まる
/// - 後: 番地を書いた。据えていなければ NULL @test(tests::a_bound_object_is_counted)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
fn give_bound<K: Counting<Vec<u8>>>(objects: &mut Table<K>, guest: &mut Guest<'_>, object: u32, out: Va) -> Result<(), Halt> {
    if object != 0 {
        retain(objects, object).map_err(stopped)?;
    }
    write_words(guest, out, &[object])
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: オブジェクトでないか、数があふれれば止まる
/// - 後: 増やした後の参照の数 @test(tests::a_held_object_is_counted)
pub fn add_ref<K: Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(retain(state.objects, this.0).map_err(stopped)?))
}

/// IDirect3DDevice8::GetDirect3D。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 参照を増やした IDirect3D8 を書いて D3D_OK。出力先が NULL なら INVALIDCALL @test(tests::a_held_object_is_counted)
pub fn get_direct3d<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let factory = device(objects, this)?.factory;
    if out.get() == 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    give(objects, &mut guest, factory, out)
}

/// IDirect3DDevice8::GetRenderTarget。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 参照を増やした描く先を書いて D3D_OK @test(tests::a_held_object_is_counted)
pub fn get_render_target<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let target = *device(objects, this)?.target;
    give(objects, &mut guest, target, out)
}

/// IDirect3DDevice8::GetDepthStencilSurface。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 参照を増やした深度の面を書いて D3D_OK。無ければ NULL を書いて D3DERR_NOTFOUND @test(tests::a_held_object_is_counted)
pub fn get_depth_stencil_surface<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    if let Some(depth) = *device(objects, this)?.depth {
        return give(objects, &mut guest, depth, out);
    }
    write_words(&mut guest, out, &[0])?;
    Ok(Answer::new(NOTFOUND))
}

/// IDirect3DDevice8::GetTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 からの段、書けない出力先なら止まる
/// - 後: 参照を増やしたテクスチャか NULL を書いて D3D_OK @test(tests::a_bound_object_is_counted)
pub fn get_texture<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, stage, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let bound = device(objects, this)?.state.word(Key::Texture(stage.0), 0);
    counted(stage, STAGE_COUNT)?;
    give_bound(objects, &mut guest, bound, out)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetStreamSource。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、16 からの流れ、書けない出力先なら止まる
/// - 後: 参照を増やした頂点バッファか NULL と、頂点の間のバイト数を書いて D3D_OK @test(tests::a_bound_object_is_counted)
pub fn get_stream_source<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, stream, out, stride): (ComObject, Index, Va, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let held = device(objects, this)?.state;
    let (bound, step) = (held.word(Key::Stream(stream.0), 0), held.word(Key::Stream(stream.0), 1));
    counted(stream, STREAMS)?;
    give_bound(objects, &mut guest, bound, out)?;
    write_words(&mut guest, stride, &[step])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetIndices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 参照を増やした番号のバッファか NULL と、足す番号を書いて D3D_OK @test(tests::a_bound_object_is_counted)
pub fn get_indices<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, out, base): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let held = device(objects, this)?.state;
    let (bound, added) = (held.word(Key::Indices, 0), held.word(Key::Indices, 1));
    give_bound(objects, &mut guest, bound, out)?;
    write_words(&mut guest, base, &[added])?;
    Ok(Answer::new(D3D_OK))
}

/// 装置 `this` の描いている間の印を `drawing` にする。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 印が変わって D3D_OK。もう `drawing` なら INVALIDCALL @test(tests::a_scene_begins_once)
fn turn<K: Deviced>(objects: &mut Table<K>, this: ComObject, drawing: bool) -> Result<Answer, Halt> {
    let held = device(objects, this)?;
    let before = core::mem::replace(held.drawing, drawing);
    Ok(Answer::new(if before == drawing { INVALIDCALL } else { D3D_OK }))
}

/// IDirect3DDevice8::BeginScene。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 描き始めて D3D_OK。描いている間なら INVALIDCALL @test(tests::a_scene_begins_once)
pub fn begin_scene<K: Deviced>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    turn(state.objects, this, true)
}

/// IDirect3DDevice8::EndScene。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 描き終えて D3D_OK。描いていなければ INVALIDCALL @test(tests::a_scene_begins_once)
pub fn end_scene<K: Deviced>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    turn(state.objects, this, false)
}

/// IDirect3DDevice8::GetDeviceCaps。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない作り方、書けない出力先なら止まる
/// - 後: 装置の D3DCAPS8 を書いて D3D_OK @test(tests::the_creation_comes_back)
pub fn get_device_caps<K: Deviced>(state: Queried<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Queried { objects, tables, mut guest, .. } = state;
    let [_, kind, _, flags] = device(objects, this)?.creation;
    let caps = tables.device_caps(DeviceType(kind), flags).ok_or_else(|| refused(D3d8Case::DeviceBehavior))?;
    write_words(&mut guest, out, &caps)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetDisplayMode。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 今の D3DDISPLAYMODE を書いて D3D_OK @test(tests::the_creation_comes_back)
pub fn get_display_mode<K: Deviced>(state: Queried<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Queried { objects, shown, mut guest, .. } = state;
    device(objects, this)?;
    write_words(&mut guest, out, &shown)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetCreationParameters。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: CreateDevice の引数を書いて D3D_OK @test(tests::the_creation_comes_back)
pub fn get_creation_parameters<K: Deviced>(state: Queried<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Queried { objects, mut guest, .. } = state;
    let creation = device(objects, this)?.creation;
    write_words(&mut guest, out, &creation)?;
    Ok(Answer::new(D3D_OK))
}
