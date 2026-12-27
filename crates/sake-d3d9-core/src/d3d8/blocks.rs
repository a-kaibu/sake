//! 状態の塊の方法: 記録・取り出し・適用。
//!
//! 実機 (guest/d3d8state.golden): 塊の番号は 1 からの空いている最も小さい数。記録中は据えた値が装置に効かず、記録・適用・取り直し・作成は
//! D3DERR_INVALIDCALL。記録した塊は触った状態だけを、種類で作った塊は種類の覆う状態だけを戻す。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, StateBlockNumber, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::block::{Block, Series, lowest_free};
use super::bound::{Bindable, release_values, set_value};
use super::cases::D3d8Case;
use super::fixed::{Deviced, device};
use super::resource::{Resourcing, stopped};
use super::shader::shader_exists;
use super::state::{State, Values};
use super::words::write_words;
use crate::common::lives::{Cleanup, pin};
use crate::common::reclaim::Reclaiming;
use crate::common::table::{Counting, Table};
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 値 `values` の持つオブジェクトを留める。
///
/// # 契約
/// - 拒む: 持つオブジェクトが無ければ止まる
/// - 後: 持つオブジェクトごとに留めが一つ増えた @test(tests::a_block_holds_what_it_recorded)
/// - 失敗: 変えうる objects — 幾つかを留めた後で止まる
fn pin_values<K: Counting<Vec<u8>>>(objects: &mut Table<K>, values: &Values) -> Result<(), Halt> {
    for (key, words) in values {
        if let Some(object) = key.held(words) {
            pin(objects, object).map_err(stopped)?;
        }
    }
    Ok(())
}

/// 値の持つオブジェクトを留めてある塊 `block` を装置 `this` に足し、番号を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、番号が尽きた、書けない出力先なら止まる
/// - 後: 塊は空いている最も小さい番号を得て D3D_OK @test(tests::a_block_holds_what_it_recorded)
/// - 失敗: 変えうる objects — 塊を足した後で書けずに止まる
fn put_block<K: Deviced>(objects: &mut Table<K>, guest: &mut Guest<'_>, this: ComObject, block: Block, out: Va) -> Result<Answer, Halt> {
    let blocks = device(objects, this)?.blocks;
    let token = lowest_free(blocks, Series { first: 1, step: 1 }).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    blocks.insert(token, block);
    write_words(guest, out, &[token])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::BeginStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 記録を始めて D3D_OK。記録中なら INVALIDCALL @test(tests::a_block_holds_what_it_recorded)
pub fn begin_state_block<K: Deviced>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let held = device(state.objects, this)?.state;
    if held.recording.is_some() {
        return Ok(Answer::new(INVALIDCALL));
    }
    held.recording = Some(Values::new());
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::EndStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 記録した塊の番号を書いて D3D_OK。記録していなければ INVALIDCALL @test(tests::a_block_holds_what_it_recorded)
/// - 失敗: 変えうる objects — 記録を終えた後で書けずに止まる
pub fn end_state_block<K: Deviced>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let Some(values) = device(objects, this)?.state.recording.take() else {
        return Ok(Answer::new(INVALIDCALL));
    };
    put_block(objects, &mut guest, this, Block::recorded(values), out)
}

/// IDirect3DDevice8::CreateStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない種類、書けない出力先なら止まる
/// - 後: 種類の覆う今の値を覚えた塊の番号を書いて D3D_OK。記録中なら INVALIDCALL @test(tests::a_block_brings_values_back)
/// - 失敗: 変えうる objects — 塊を足した後で書けずに止まる
pub fn create_state_block<K: Deviced + Counting<Vec<u8>>>(state: Resourcing<'_, K>, (this, kind, out): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let held = device(objects, this)?.state;
    if held.recording.is_some() {
        return Ok(Answer::new(INVALIDCALL));
    }
    if kind.0 > 3 {
        return Err(refused(D3d8Case::BlockType));
    }
    let block = Block::new(kind.0, held);
    pin_values(objects, &block.values)?;
    put_block(objects, &mut guest, this, block, out)
}

/// 装置 `this` の、記録していないときの塊 `token` への問い `ask` の答え。
///
/// # 契約
/// - 拒む: 装置でないか、作っていない番号か、中身を測っていない種類 0 の塊なら止まる
/// - 後: 記録中なら `None`、他は `ask` の答え @test(tests::a_block_brings_values_back)
fn with_block<K: Deviced, T>(objects: &mut Table<K>, this: ComObject, token: StateBlockNumber, ask: fn(&Block, &State) -> T) -> Result<Option<T>, Halt> {
    let held = device(objects, this)?;
    if held.state.recording.is_some() {
        return Ok(None);
    }
    let block = held.blocks.get(&token.0).ok_or_else(|| refused(D3d8Case::BlockToken))?;
    if block.kind() == Some(0) {
        return Err(refused(D3d8Case::BlockType));
    }
    Ok(Some(ask(block, held.state)))
}

/// IDirect3DDevice8::ApplyStateBlock。
pub struct ApplyStateBlock<K>(PhantomData<K>);

impl<K: Bindable + 'static> Reclaiming for ApplyStateBlock<K> {
    type Args = (ComObject, StateBlockNumber);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::ApplyStateBlock。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、作っていない番号、種類 0 の塊、消したシェーダーを覚えた塊なら止まる
    /// - 後: 塊の覆う状態を覚えた値に戻して D3D_OK。記録中なら INVALIDCALL @test(tests::a_block_brings_values_back)
    /// - 失敗: 変えうる objects — 途中まで戻して止まる
    fn run(state: Resourcing<'_, K>, (this, token): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let mut freed = Cleanup::default();
        let Some(values) = with_block(state.objects, this, token, Block::applied)? else {
            return Ok((INVALIDCALL, freed));
        };
        for (key, words) in values {
            let held = device(state.objects, this)?;
            if words.first().is_some_and(|handle| !shader_exists(key, *handle, held.vertex_shaders, held.pixel_shaders)) {
                return Err(refused(D3d8Case::ShaderHandle));
            }
            freed.append(set_value(state.objects, this, key, words)?);
        }
        Ok((D3D_OK, freed))
    }
}

/// IDirect3DDevice8::CaptureStateBlock。
pub struct CaptureStateBlock<K>(PhantomData<K>);

impl<K: Bindable + 'static> Reclaiming for CaptureStateBlock<K> {
    type Args = (ComObject, StateBlockNumber);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::CaptureStateBlock。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、作っていない番号、種類 0 の塊なら止まる
    /// - 後: 塊の覆う状態の今の値を覚え直して D3D_OK。記録中なら INVALIDCALL @test(tests::a_block_holds_what_it_recorded)
    fn run(state: Resourcing<'_, K>, (this, token): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Some(values) = with_block(state.objects, this, token, Block::captured)? else {
            return Ok((INVALIDCALL, Cleanup::default()));
        };
        pin_values(state.objects, &values)?;
        let block = device(state.objects, this)?.blocks.get_mut(&token.0).ok_or_else(|| refused(D3d8Case::BlockToken))?;
        let old = core::mem::replace(&mut block.values, values);
        Ok((D3D_OK, release_values(state.objects, old)?))
    }
}

/// IDirect3DDevice8::DeleteStateBlock。
pub struct DeleteStateBlock<K>(PhantomData<K>);

impl<K: Bindable + 'static> Reclaiming for DeleteStateBlock<K> {
    type Args = (ComObject, StateBlockNumber);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::DeleteStateBlock。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でないか、作っていない番号なら止まる
    /// - 後: 塊を消し、番号を空けて D3D_OK @test(tests::a_block_holds_what_it_recorded)
    fn run(state: Resourcing<'_, K>, (this, token): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let block = device(state.objects, this)?.blocks.remove(&token.0).ok_or_else(|| refused(D3d8Case::BlockToken))?;
        Ok((D3D_OK, release_values(state.objects, block.values)?))
    }
}
