//! 装置に据えるオブジェクト: 標本のテクスチャ・頂点の流れ・インデックスのバッファ・シェーダーと、流れの割合。
//!
//! 実機 (guest/d3d9state.golden・guest/d3d9param.golden・guest/d3d9bind.golden): 据えても見せる参照は増えず、読むと一つ増える。

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, Index, Number, Offset};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::set_value;
use crate::common::lives::{Cleanup, retain};
use crate::common::reclaim::Reclaiming;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, device, kind, refused, stopped, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::object::{Kind, Private};
use crate::d3d9::state::Key;

/// D3DSTREAMSOURCE_INDEXEDDATA。
const INDEXED_DATA: u32 = 0x4000_0000;
/// D3DSTREAMSOURCE_INSTANCEDATA。
const INSTANCE_DATA: u32 = 0x8000_0000;

/// 装置 `this` の状態 `key` に据えたオブジェクト (無ければ 0) を `out` に書き、その参照を一つ増やす。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: `out` に据えたオブジェクトの番地 @test(tests::a_bound_object_reads_back_with_a_reference)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
fn lend(objects: &mut Table<Kind, Private>, guest: &mut Guest<'_>, this: u32, key: Key, out: Va) -> Result<(), Halt> {
    let bound = device(objects, this)?.state.bound(key);
    if let Some(object) = bound {
        retain(objects, object).map_err(stopped)?;
    }
    write_words(guest, out, &[bound.absent(Absent::Unset, 0)])
}

/// 装置 `this` に `key` の値 `words` を据えて D3D_OK。
fn bind(state: Calling<'_>, this: u32, key: Key, words: &[u32]) -> Result<(u32, Cleanup<Va>), Halt> {
    Ok((D3D_OK, set_value(state.objects, this, key, words.into())?))
}

/// IDirect3DDevice9::SetTexture の、答えと返すもの。
pub struct SetTexture;

impl Reclaiming for SetTexture {
    type Args = (ComObject, Index, ComObject);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetTexture。
    ///
    /// # 契約
    /// - 拒む: 装置でない、無い標本の番号、NULL でもテクスチャでもないものなら止まる
    /// - 後: 標本に `texture` が据わる (NULL なら何も)。前に据えていた参照の無いテクスチャは消える @test(tests::a_bound_object_reads_back_with_a_reference)
    fn run(state: Calling<'_>, (this, sampler, texture): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if texture.0 != 0 && !matches!(kind(state.objects, texture.0)?, Kind::Texture(_)) {
            return Err(refused(D3d9Case::NotTexture));
        }
        let key = Key::Texture(sampler.0);
        if !key.known() {
            return Err(refused(D3d9Case::StateIndex));
        }
        bind(state, this.0, key, &[texture.0])
    }
}

/// IDirect3DDevice9::GetTexture。
///
/// # 契約
/// - 拒む: 装置でない、無い標本の番号、書けない出力先なら止まる
/// - 後: 据えたテクスチャ (無ければ NULL) を書き、その参照が一つ増える @test(tests::a_bound_object_reads_back_with_a_reference)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_texture(state: Calling<'_>, (this, sampler, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let key = Key::Texture(sampler.0);
    if !key.known() {
        return Err(refused(D3d9Case::StateIndex));
    }
    lend(objects, &mut guest, this.0, key, out)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::SetStreamSource の、答えと返すもの。
pub struct SetStreamSource;

impl Reclaiming for SetStreamSource {
    type Args = (ComObject, Index, ComObject, Offset, DataLength);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetStreamSource。
    ///
    /// # 契約
    /// - 拒む: 装置でない、16 番からの流れ、NULL でも頂点バッファでもないもの、ブロックの記録中の 0 でない始まりなら止まる
    /// - 後: 流れの元は `buffer` の `offset` バイト目からの `stride` バイトずつ (NULL なら無い)。前に据えていた参照の無い頂点バッファは消える @test(tests::a_stream_reads_back_with_its_start_and_stride)
    fn run(state: Calling<'_>, (this, stream, buffer, offset, stride): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if buffer.0 != 0 && !matches!(kind(state.objects, buffer.0)?, Kind::VertexBuffer(_)) {
            return Err(refused(D3d9Case::NotVertexBuffer));
        }
        let key = Key::Stream(stream.0);
        if !key.known() {
            return Err(refused(D3d9Case::StreamIndex));
        }
        // 始まりのある流れをブロックが覚えるかは測っていない。
        if offset.0 != 0 && device(state.objects, this.0)?.state.recording.is_some() {
            return Err(refused(D3d9Case::RecordingCall));
        }
        let words = if buffer.0 == 0 { [0; 3] } else { [buffer.0, offset.0, stride.0] };
        bind(state, this.0, key, &words)
    }
}

/// IDirect3DDevice9::GetStreamSource。
///
/// # 契約
/// - 拒む: 装置でない、16 番からの流れ、書けない出力先なら止まる
/// - 後: 流れの元の頂点バッファ (無ければ NULL)・始まり・頂点一つのバイト数 (無ければ 0) を書き、頂点バッファの参照が一つ増える @test(tests::a_stream_reads_back_with_its_start_and_stride)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_stream_source(state: Calling<'_>, (this, stream, out, offset, stride): (ComObject, Index, Va, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let key = Key::Stream(stream.0);
    if !key.known() {
        return Err(refused(D3d9Case::StreamIndex));
    }
    let [_, start, step] = device(objects, this.0)?.state.words(key).ok_or(Halt::Broken(Broken::State("三語でない頂点の流れ")))?;
    lend(objects, &mut guest, this.0, key, out)?;
    write_words(&mut guest, offset, &[start])?;
    write_words(&mut guest, stride, &[step])?;
    Ok(Answer::new(D3D_OK))
}

/// 流れ `stream` の割合 `setting` を実機が受けるか。
///
/// # 契約
/// - 後: 0、インデックスと実体の両方の印、0 番の流れの実体の印は偽。他は真 @test(tests::only_taken_frequencies_are_kept) @kani(d3d9_stream_frequencies)
const fn takes_frequency(stream: u32, setting: u32) -> bool {
    let (indexed, instanced) = (setting & INDEXED_DATA != 0, setting & INSTANCE_DATA != 0);
    setting != 0 && !(instanced && (indexed || stream == 0))
}

/// IDirect3DDevice9::SetStreamSourceFreq の、答えと返すもの。
pub struct SetStreamSourceFreq;

impl Reclaiming for SetStreamSourceFreq {
    type Args = (ComObject, Index, Number);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetStreamSourceFreq。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、16 番からの流れなら止まる
    /// - 後: [`takes_frequency`] の割合を覚えて D3D_OK、他は何も変えず INVALIDCALL @test(tests::only_taken_frequencies_are_kept)
    fn run(state: Calling<'_>, (this, stream, setting): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        device(state.objects, this.0)?;
        let key = Key::Frequency(stream.0);
        if !key.known() {
            return Err(refused(D3d9Case::StreamIndex));
        }
        if !takes_frequency(stream.0, setting.0) {
            return Ok((INVALIDCALL, Cleanup::default()));
        }
        bind(state, this.0, key, &[setting.0])
    }
}

/// IDirect3DDevice9::GetStreamSourceFreq。
///
/// # 契約
/// - 拒む: 装置でない、16 番からの流れ、書けない出力先なら止まる
/// - 後: 流れの割合 (設定していなければ 1) @test(tests::only_taken_frequencies_are_kept)
pub fn get_stream_source_freq(state: Calling<'_>, (this, stream, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let key = Key::Frequency(stream.0);
    if !key.known() {
        return Err(refused(D3d9Case::StreamIndex));
    }
    let Some(words) = device(objects, this.0)?.state.value(key) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::SetIndices の、答えと返すもの。
pub struct SetIndices;

impl Reclaiming for SetIndices {
    type Args = (ComObject, ComObject);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetIndices。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、NULL でもインデックスのバッファでもないものなら止まる
    /// - 後: `buffer` が据わる (NULL なら何も)。前に据えていた参照の無いバッファは消える @test(tests::a_bound_object_reads_back_with_a_reference)
    fn run(state: Calling<'_>, (this, buffer): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if buffer.0 != 0 && !matches!(kind(state.objects, buffer.0)?, Kind::IndexBuffer(_)) {
            return Err(refused(D3d9Case::NotIndexBuffer));
        }
        bind(state, this.0, Key::Indices, &[buffer.0])
    }
}

/// IDirect3DDevice9::GetIndices。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 据えたインデックスのバッファ (無ければ NULL) を書き、その参照が一つ増える @test(tests::a_bound_object_reads_back_with_a_reference)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_indices(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    lend(objects, &mut guest, this.0, Key::Indices, out)?;
    Ok(Answer::new(D3D_OK))
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
