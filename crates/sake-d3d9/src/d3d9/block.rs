//! 状態のブロック (IDirect3DStateBlock9): 記録・取り直し・適用。
//!
//! 実機 (guest/d3d9block.golden): 記録中は据えた値が装置に効かず、作ること・取り直し・適用・重ねた記録は D3DERR_INVALIDCALL。記録したブロックは
//! 触った状態だけを、種類で作ったブロックは種類の覆う状態だけを戻す。種類 0 は作れて何も覆わない。

use sake::guest::Va;
use sake::win::args::{ComObject, ValueType};
use super::image::put_words;
use super::object::{Kind, give_child};
use super::state::{Values, clear_value, keep_values, release_values, set_value};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
pub(super) use sake_d3d9_core::d3d9::block::Block;
use sake_d3d9_core::d3d9::block::Change;

/// 実機が拒む、初めのブロックの種類 (D3DSTATEBLOCKTYPE)。
const INVALID_KIND: u32 = 4;
/// 装置 `this` の値 `now` を `block` に取り直す。
///
/// # 契約
/// - 前: `now` は `block` の装置の今の値から作った @caller
/// - 拒む: ブロックでないか、前の値の持つオブジェクトを消せなければ `api` の `End`
/// - 後: ブロックの値は `now` で、その持つオブジェクトを留め、前の値の留めを外した @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前のオブジェクトを消す途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Values) -> Result<(), End>)]
fn replace(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, block: u32, now: Values) -> Result<(), End> {
    keep_values(ctx.dll_mut(), api, &now)?;
    let before = std::mem::replace(&mut ctx.dll_mut().block_mut(api, block)?.values, now);
    release_values(ctx, api, before)
}

/// IDirect3DDevice9::CreateStateBlock。
///
/// # 契約
/// - 拒む: 装置でない、4 より大きい種類、書けない出力先、尽きた資源なら `End`
/// - 後: 記録中は何も書かず INVALIDCALL、種類 4 は NULL を書いて INVALIDCALL、他は今の値を覚えた参照 1 の新しいブロック @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_state_block(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateStateBlock";
    let state = &ctx.dll().device(API, this.0)?.state;
    if state.recording.is_some() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    match kind.0 {
        ..INVALID_KIND => {}
        INVALID_KIND => {
            put_words(ctx, API, out.get(), &[0])?;
            return Ok(Reply::Return(INVALIDCALL));
        }
        _ => return Err(unsupported(API, D3d9Case::BlockType)),
    }
    let block = Block::new(this.0, kind.0, state);
    keep_values(ctx.dll_mut(), API, &block.values)?;
    give_child(ctx, API, this.0, Kind::StateBlock(block), out.get())
}

/// IDirect3DDevice9::BeginStateBlock。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 記録中なら INVALIDCALL で何も変わらず、他は空の記録を始めて D3D_OK @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn begin_state_block(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let recording = &mut ctx.dll_mut().device_mut("IDirect3DDevice9::BeginStateBlock", this.0)?.state.recording;
    if recording.is_some() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    *recording = Some(Values::new());
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::EndStateBlock。
///
/// # 契約
/// - 拒む: 装置でない、書けない出力先、尽きた資源なら `End`
/// - 後: 記録していなければ何も書かず INVALIDCALL、他は記録した値を覚えた参照 1 の新しいブロック。値の持つオブジェクトの留めはブロックへ移る @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取り出した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn end_state_block(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::EndStateBlock";
    let Some(values) = ctx.dll_mut().device_mut(API, this.0)?.state.recording.take() else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    give_child(ctx, API, this.0, Kind::StateBlock(Block::recorded(this.0, values)), out.get())
}

/// IDirect3DStateBlock9::Capture。
///
/// # 契約
/// - 拒む: ブロックでないか、前の値の持つオブジェクトを消せなければ `End`
/// - 後: 装置が記録中なら INVALIDCALL で何も変わらず、他は [`Block::captured`] の値を覚えて D3D_OK @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前のオブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn capture(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DStateBlock9::Capture";
    let block = ctx.dll().block(API, this.0)?;
    let state = &ctx.dll().device(API, block.device)?.state;
    if state.recording.is_some() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let now = block.captured(state);
    replace(ctx, API, this.0, now)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DStateBlock9::Apply。
///
/// # 契約
/// - 拒む: ブロックでないか、前の値の持つオブジェクトを消せなければ `End`
/// - 後: 装置が記録中なら INVALIDCALL で何も変わらず、他は[`Block::applied`] の変更を全て行って D3D_OK @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn apply(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DStateBlock9::Apply";
    let block = ctx.dll().block(API, this.0)?;
    let device = block.device;
    let state = &ctx.dll().device(API, device)?.state;
    if state.recording.is_some() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    for change in block.applied(state) {
        match change {
            Change::Set(key, words) => set_value(ctx, API, device, key, words)?,
            Change::Clear(key) => clear_value(ctx, API, device, key)?,
        }
    }
    Ok(Reply::Return(D3D_OK))
}
