//! 状態の塊: 記録・取り出し・適用。
//!
//! 実機 (guest/d3d8state.golden): 塊の番号は 1 からの空いている最も小さい数。記録中は据えた値が装置に効かず、記録・適用・取り直し・作成は
//! D3DERR_INVALIDCALL。記録した塊は触った状態だけを、種類で作った塊は種類の覆う状態だけを戻す。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{ComObject, StateBlockNumber, ValueType};
use std::collections::BTreeMap;

use super::image::put_words;
use super::object::pin;
use super::state::{State, Values, release_values, set_value};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;

/// 塊の覆う状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Scope {
    /// 種類 (D3DSTATEBLOCKTYPE) の覆う状態。
    #[save(1)]
    Kind(#[save(1)] u32),
    /// 記録中に触った状態。
    #[save(2)]
    Recorded,
}

/// 一つの塊。
#[derive(Debug, Save)]
pub(super) struct Block {
    /// 覆う状態。
    #[save(1)]
    scope: Scope,
    /// 覚えた値。
    #[save(2)]
    pub(super) values: Values,
}

/// `used` に無い、`first` から `step` ずつの最も小さい番号。
///
/// # 契約
/// - 拒む: 番号が尽きれば `None`
/// - 後: 空いている最も小さい番号 @test(sake::guests d3d8state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
pub(super) fn lowest_free<T>(used: &BTreeMap<u32, T>, first: u32, step: u32) -> Option<u32> {
    let mut candidate = first;
    while used.contains_key(&candidate) {
        candidate = candidate.checked_add(step)?;
    }
    Some(candidate)
}

/// 記録した塊 `values` の番号の、状態 `state` での今の値。
///
/// # 契約
/// - 後: `values` の番号ごとの今の値。値の無い番号は抜ける @test(sake::guests d3d8state::the_default_host_matches_windows)
fn recorded(values: &Values, state: &State) -> Values {
    let mut now = Values::new();
    for key in values.keys() {
        if let Some(words) = state.value(*key) {
            now.insert(*key, words.to_vec());
        }
    }
    now
}

/// 種類 `kind` の塊が覚える、状態 `state` の今の値。
///
/// # 契約
/// - 後: 据えた番号のうち、種類の覆う番号の今の値 @test(sake::guests d3d8state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (無い種類は何も覆わない)
fn covered(kind: u32, state: &State) -> Values {
    let mut now = Values::new();
    for (key, words) in &state.values {
        if key.covered(kind) {
            now.insert(*key, words.clone());
        }
    }
    now
}

impl Block {
    /// 状態 `state` の今の値で覚え直した値。
    ///
    /// # 契約
    /// - 後: 記録した塊なら覚えている番号の、種類の塊なら種類の覆う据えた番号の、今の値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    fn captured(&self, state: &State) -> Values {
        match self.scope {
            Scope::Recorded => recorded(&self.values, state),
            Scope::Kind(kind) => covered(kind, state),
        }
    }

    /// 塊を当てると据える値。`now` は装置の今の値。
    ///
    /// # 契約
    /// - 後: 覚えた値と、種類の塊が覆うが作ったときには据えていなかった番号の初めの値 @test(sake::guests d3d8state::the_default_host_matches_windows)
    fn applied(&self, now: &Values) -> Values {
        let mut values = self.values.clone();
        if let Scope::Kind(kind) = self.scope {
            for key in now.keys() {
                if let (true, false, Some(words)) = (key.covered(kind), self.values.contains_key(key), key.initial()) {
                    values.insert(*key, words.to_vec());
                }
            }
        }
        values
    }
}

/// 塊 `block` を装置 `this` に足し、番号を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ `api` の `End`
/// - 後: 塊は値の持つオブジェクトを留めて、空いている最も小さい番号を得た @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊を足した後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Block, u32) -> Result<Reply, End>)]
fn keep(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, block: Block, out: u32) -> Result<Reply, End> {
    for (key, words) in &block.values {
        if let Some(object) = key.held(words) {
            pin(ctx.dll_mut(), api, object)?;
        }
    }
    put_block(ctx, api, this, block, out)
}

/// 値の持つオブジェクトを留めてある塊 `block` を装置 `this` に足し、番号を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ `api` の `End`
/// - 後: 塊は空いている最も小さい番号を得た @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊を足した後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Block, u32) -> Result<Reply, End>)]
fn put_block(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, block: Block, out: u32) -> Result<Reply, End> {
    let blocks = &mut ctx.dll_mut().device_mut(api, this)?.blocks;
    let token = lowest_free(blocks, 1, 1).ok_or(End::Limit(kome::Resource::Objects))?;
    blocks.insert(token, block);
    put_words(ctx, api, out, &[token])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::BeginStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 記録を始めて D3D_OK。記録中なら INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn begin_state_block(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::BeginStateBlock";
    let state = &mut ctx.dll_mut().device_mut(API, this.0)?.state;
    if state.recording.is_some() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    state.recording = Some(Values::new());
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::EndStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 記録した塊の番号を書いて D3D_OK。記録していなければ INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を終えた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn end_state_block(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::EndStateBlock";
    let Some(values) = ctx.dll_mut().device_mut(API, this.0)?.state.recording.take() else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_block(ctx, API, this.0, Block { scope: Scope::Recorded, values }, out.get())
}

/// IDirect3DDevice8::CreateStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない種類、書けない出力先なら `End`
/// - 後: 種類の覆う今の値を覚えた塊の番号を書いて D3D_OK。記録中なら INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊を足した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_state_block(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateStateBlock";
    let state = &ctx.dll().device(API, this.0)?.state;
    if state.recording.is_some() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if kind.0 > 3 {
        return Err(unsupported(API, D3d8Case::BlockType));
    }
    let mut block = Block { scope: Scope::Kind(kind.0), values: Values::new() };
    block.values = block.captured(state);
    keep(ctx, API, this.0, block, out.get())
}

/// 装置 `this` の、記録していないときの塊 `token` への問い `ask` の答え。
///
/// # 契約
/// - 拒む: 装置でないか、作っていない番号か、中身を測っていない種類 0 の塊なら `api` の `End`
/// - 後: 記録中なら `None`、他は `ask` の答え @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn with_block<T, F: FnOnce(&Block, &State) -> T>(d3d: &D3d8, api: &'static str, this: u32, token: u32, ask: F) -> Result<Option<T>, End> {
    let device = d3d.device(api, this)?;
    if device.state.recording.is_some() {
        return Ok(None);
    }
    let block = device.blocks.get(&token).ok_or(unsupported(api, D3d8Case::BlockToken))?;
    if block.scope == Scope::Kind(0) {
        return Err(unsupported(api, D3d8Case::BlockType));
    }
    Ok(Some(ask(block, &device.state)))
}

/// IDirect3DDevice8::ApplyStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、種類 0 の塊、消したシェーダーを覚えた塊なら `End`
/// - 後: 塊の覆う状態を覚えた値に戻して D3D_OK。記録中なら INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで戻して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, StateBlockNumber)) -> Result<Reply, End>)]
pub(super) fn apply_state_block(ctx: &mut Ctx<'_, '_, D3d8>, (this, token): (ComObject, StateBlockNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ApplyStateBlock";
    let Some(values) = with_block(ctx.dll(), API, this.0, token.0, |block, state| block.applied(&state.values))? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    for (key, words) in values {
        let device = ctx.dll().device(API, this.0)?;
        if words.first().is_some_and(|handle| !device.shader_exists(key, *handle)) {
            return Err(unsupported(API, D3d8Case::ShaderHandle));
        }
        set_value(ctx, API, this.0, key, words)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::CaptureStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、種類 0 の塊なら `End`
/// - 後: 塊の覆う状態の今の値を覚え直して D3D_OK。記録中なら INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の値を返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, StateBlockNumber)) -> Result<Reply, End>)]
pub(super) fn capture_state_block(ctx: &mut Ctx<'_, '_, D3d8>, (this, token): (ComObject, StateBlockNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CaptureStateBlock";
    let Some(values) = with_block(ctx.dll(), API, this.0, token.0, Block::captured)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    for (key, words) in &values {
        if let Some(object) = key.held(words) {
            pin(ctx.dll_mut(), API, object)?;
        }
    }
    let block = ctx.dll_mut().device_mut(API, this.0)?.blocks.get_mut(&token.0).ok_or(unsupported(API, D3d8Case::BlockToken))?;
    let old = std::mem::replace(&mut block.values, values);
    release_values(ctx, API, old)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::DeleteStateBlock。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、作っていない番号なら `End`
/// - 後: 塊を消し、番号を空けて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, StateBlockNumber)) -> Result<Reply, End>)]
pub(super) fn delete_state_block(ctx: &mut Ctx<'_, '_, D3d8>, (this, token): (ComObject, StateBlockNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DeleteStateBlock";
    let block = ctx.dll_mut().device_mut(API, this.0)?.blocks.remove(&token.0).ok_or(unsupported(API, D3d8Case::BlockToken))?;
    release_values(ctx, API, block.values)?;
    Ok(Reply::Return(D3D_OK))
}
