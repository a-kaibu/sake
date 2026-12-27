//! 装置の状態への値の据え方と、テクスチャ・頂点の流れ・番号のバッファを据える方法。
//!
//! 実機 (guest/d3d8state.golden): 据えても見える参照は増えないが、据えた物は参照が無くなっても残る。NULL を据えると物だけが外れ、
//! 頂点の間のバイト数と足す番号は前のまま。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::cases::D3d8Case;
use super::fixed::{Deviced, device};
use super::held::within;
use super::resource::{Resourcing, stopped};
use super::state::{Key, STAGE_COUNT, STREAMS};
use crate::common::D3D_OK;
use crate::common::lives::{Cleanup, pin, unpin};
use crate::common::reclaim::Reclaiming;
use crate::common::table::{Counting, Table};

#[cfg(test)]
pub(super) mod tests;

/// 装置に据えられる物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    /// テクスチャ。
    Texture,
    /// 頂点バッファ。
    Vertices,
    /// 番号のバッファ。
    Indices,
    /// 据えられない物。
    Other,
}

/// 据える方法が種類に尋ねること。
pub trait Bindable: Deviced + Counting<Vec<u8>> {
    /// 据えられる物の種類。
    fn binding(&self) -> Binding;
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 据える物 `object` が NULL か、種類 `wanted` か。
///
/// # 契約
/// - 拒む: 違えば止まる
/// - 後: `object` は据えられる @test(tests::only_the_right_kind_is_bound)
fn bindable<K: Bindable>(objects: &Table<K>, object: u32, wanted: Binding) -> Result<(), Halt> {
    let fits = object == 0 || objects.get(&object).is_some_and(|found| found.kind.binding() == wanted);
    if fits { Ok(()) } else { Err(refused(D3d8Case::NotDirect3dObject)) }
}

/// 値 `values` の持つオブジェクトの留めを外す。
///
/// # 契約
/// - 前: `values` は留めた値で、もうどの表にも無い @caller
/// - 拒む: 留めが無ければ止まる
/// - 後: 全ての留めを外し、返すもの @test(tests::a_dropped_object_is_handed_back)
///
/// # Errors
/// 上の拒む場合。
pub fn release_values<K: Counting<Vec<u8>>, I: IntoIterator<Item = (Key, Vec<u32>)>>(objects: &mut Table<K>, values: I) -> Result<Cleanup<Va>, Halt> {
    let mut freed = Cleanup::default();
    for (key, words) in values {
        if let Some(object) = key.held(&words) {
            freed.append(unpin(objects, object).map_err(stopped)?);
        }
    }
    Ok(freed)
}

/// 装置 `this` の状態 `key` に値 `words` を据える。塊を記録しているときは装置の値を変えず、塊に足す。
///
/// # 契約
/// - 拒む: 装置でないか、値の持つオブジェクトが無ければ止まる
/// - 後: 値が `words` になり、値の持つオブジェクトを留め、前の値の持つオブジェクトの留めを外した返すもの @test(tests::a_dropped_object_is_handed_back)
/// - 失敗: 変えうる objects — 留めた後で装置でなく止まる
///
/// # Errors
/// 上の拒む場合。
pub fn set_value<K: Bindable>(objects: &mut Table<K>, this: ComObject, key: Key, words: Vec<u32>) -> Result<Cleanup<Va>, Halt> {
    if let Some(object) = key.held(&words) {
        pin(objects, object).map_err(stopped)?;
    }
    let old = device(objects, this)?.state.put(key, words);
    release_values(objects, old.map(|words| (key, words)))
}

/// 据える物と、それに添える語。
#[derive(Clone, Copy)]
struct Pair {
    object: u32,
    word: u32,
}

/// 装置 `this` の `key` に物と語を据える。NULL なら語は前のまま。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 物と語を据えた返すもの @test(tests::a_null_keeps_the_stride)
fn set_pair<K: Bindable>(objects: &mut Table<K>, this: ComObject, key: Key, Pair { object, word }: Pair) -> Result<Cleanup<Va>, Halt> {
    let word = if object == 0 { device(objects, this)?.state.word(key, 1) } else { word };
    set_value(objects, this, key, vec![object, word])
}

/// IDirect3DDevice8::SetTexture。
pub struct SetTexture<K>(PhantomData<K>);

impl<K: Bindable + 'static> Reclaiming for SetTexture<K> {
    type Args = (ComObject, Index, ComObject);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::SetTexture。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、8 からの段、テクスチャでない物なら止まる
    /// - 後: 段にテクスチャか NULL を据えて D3D_OK @test(tests::only_the_right_kind_is_bound)
    fn run(state: Resourcing<'_, K>, (this, stage, texture): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        device(state.objects, this)?;
        if !within(stage, STAGE_COUNT) {
            return Err(refused(D3d8Case::StateNumber));
        }
        bindable(state.objects, texture.0, Binding::Texture)?;
        Ok((D3D_OK, set_value(state.objects, this, Key::Texture(stage.0), vec![texture.0])?))
    }
}

/// IDirect3DDevice8::SetStreamSource。
pub struct SetStreamSource<K>(PhantomData<K>);

impl<K: Bindable + 'static> Reclaiming for SetStreamSource<K> {
    type Args = (ComObject, Index, ComObject, DataLength);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::SetStreamSource。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、16 からの流れ、頂点バッファでない物なら止まる
    /// - 後: 流れに頂点バッファと頂点の間のバイト数を据えて D3D_OK。NULL ならバイト数は前のまま @test(tests::a_null_keeps_the_stride)
    fn run(state: Resourcing<'_, K>, (this, stream, buffer, stride): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        device(state.objects, this)?;
        if !within(stream, STREAMS) {
            return Err(refused(D3d8Case::StateNumber));
        }
        bindable(state.objects, buffer.0, Binding::Vertices)?;
        Ok((D3D_OK, set_pair(state.objects, this, Key::Stream(stream.0), Pair { object: buffer.0, word: stride.0 })?))
    }
}

/// IDirect3DDevice8::SetIndices。
pub struct SetIndices<K>(PhantomData<K>);

impl<K: Bindable + 'static> Reclaiming for SetIndices<K> {
    type Args = (ComObject, ComObject, Index);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::SetIndices。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でないか、番号のバッファでない物なら止まる
    /// - 後: 番号のバッファと足す番号を据えて D3D_OK。NULL なら足す番号は前のまま @test(tests::a_null_keeps_the_stride)
    fn run(state: Resourcing<'_, K>, (this, buffer, base): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        device(state.objects, this)?;
        bindable(state.objects, buffer.0, Binding::Indices)?;
        Ok((D3D_OK, set_pair(state.objects, this, Key::Indices, Pair { object: buffer.0, word: base.0 })?))
    }
}
