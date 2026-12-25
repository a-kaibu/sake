//! IDirect3DDevice7 の状態ブロック — Begin/End の録画と Create/Apply/Capture/Delete。
//!
//! 実機 (RGB エミュレーション) の規則 (guest/d3d7sb.golden):
//! - トークンは 1 からの連番で、begin/end と create が同じ番号を分け合う
//! - 録画の間は SetRenderState が装置に効かずブロックにだけ録られる
//! - apply は録られたステートだけを戻し、録っていないステートは触らない
//! - create/capture は種類で選ぶ — 1 (ALL) は全部、3 (VERTEX) は頂点の系、2 (PIXEL) はそれ以外
//! - 消したトークンの apply は何もせず DD_OK、もう一度消すと 0x88760834
//! - 割り当てたことのないトークンの apply は実機でクラッシュする — ここでは契約違反として終わる

use crate::win::cases::DdrawCase;
use super::super::api::{DD_OK, write_out};
use super::super::Rasterizer;
use super::super::tables::state_default;
use super::{E_INVALIDARG, device7, device7_mut};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::Reply;
use crate::win::ddraw::StateBlock;

/// begin を重ねたときのエラー (実機: d3d7sb.golden の sb-double)。
const D3DERR_INBEGINSTATEBLOCK: u32 = 0x8876_0835;
/// begin していないのに end したときのエラー (実機: sb-end0)。
const D3DERR_NOTINBEGINSTATEBLOCK: u32 = 0x8876_0836;
/// 消したトークンをもう一度消したときのエラー (実機: sb-del2)。
const D3DERR_INVALIDSTATEBLOCK: u32 = 0x8876_0834;

/// 頂点の系のレンダーステート — create/capture の VERTEX (3) に入る。
/// ambient (139) が VERTEX に入り PIXEL に入らないことは実機で確かめた (sb-capvres/sb-capres)。
/// 他は DirectX 7 のドキュメントの頂点処理の系 (照明・材料) で、測定はまだ無い。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 頂点の系なら真
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> bool)]
const fn is_vertex_state(state: u32) -> bool {
    matches!(state, 29 | 32 | 137 | 139 | 140 | 141 | 145 | 146 | 147 | 148)
}

/// 種類で選んだステートを装置から撮る — 1 (ALL) は全部、3 (VERTEX) は頂点の系、
/// 2 (PIXEL) はそれ以外。0 はどれにも合わず空になる (種類 0 の create は実機も DD_OK)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: (ステート, 値) の列 — 有効なステートだけを種類で選んだもの
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u32; 256], u32) -> Vec<(u32, u32)>)]
fn capture_states(states: &[u32; 256], kind: u32) -> Vec<(u32, u32)> {
    let mut pairs = Vec::new();
    for (index, value) in states.iter().enumerate() {
        if state_default(Rasterizer::Rgb, index).is_none() {
            continue;
        }
        let st = u32::try_from(index).unwrap_or(0);
        let vertex = is_vertex_state(st);
        let wanted = match kind {
            1 => true,
            3 => vertex,
            2 => !vertex,
            _ => false,
        };
        if wanted {
            pairs.push((st, *value));
        }
    }
    pairs
}

/// 装置 `this` のトークン `token` のブロックの場所と、装置の今のレンダーステート。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないか、トークン 0 や割り当てたことのないトークンなら `End`
/// - 後: ブロックの場所 (消したブロックなら `None` の場所) と今のステートの表
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32, u32) -> Result<(&mut Option<StateBlock>, &[u32; 256]), End>)]
fn block_slot<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32, token: u32) -> Result<(&'a mut Option<StateBlock>, &'a [u32; 256]), End> {
    let index = block_index(api, token)?;
    let dev = device7_mut(ddraw, api, this)?;
    let slot = dev.state_blocks.get_mut(index).ok_or(unsupported(api, DdrawCase::UnallocatedStateBlock))?;
    Ok((slot, &dev.states))
}

/// トークンを配列の番号に引く — 0 は実機でクラッシュするので契約違反とする。
///
/// # 契約
/// - 拒む: トークン 0 なら `End`
/// - 後: 配列の番号 (範囲の外れは呼び出し側が none として扱う)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<usize, End>)]
fn block_index(api: &'static str, token: u32) -> Result<usize, End> {
    if token == 0 {
        return Err(unsupported(api, DdrawCase::StateBlockTokenZero));
    }
    Ok(usize::try_from(token.saturating_sub(1)).unwrap_or(usize::MAX))
}

/// IDirect3DDevice7::BeginStateBlock。レンダーステートの録画を始める。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: 録画の外なら録画を始めて DD_OK。録画の最中なら 0x88760835
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn begin_state_block(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::BeginStateBlock";
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if dev.recording.is_some() {
        return Ok(Reply::Return(D3DERR_INBEGINSTATEBLOCK));
    }
    dev.recording = Some(Vec::new());
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice7::EndStateBlock。録画を終えてトークンを出す。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 録画の最中ならトークン (1 からの連番) を書いて DD_OK。録画の外なら 0x88760836 で出力先は触らない
///   (d3d7sb.golden の sb-end0-t)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先の検査で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn end_state_block(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::EndStateBlock";
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    let Some(recorded) = dev.recording.take() else {
        return Ok(Reply::Return(D3DERR_NOTINBEGINSTATEBLOCK));
    };
    dev.state_blocks.push(Some(super::super::StateBlock(0, recorded)));
    let token = u32::try_from(dev.state_blocks.len()).unwrap_or(0);
    write_out(ctx, API, out, &token.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice7::CreateStateBlock。今の状態を種類で選んで撮り、トークンを出す。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 種類 0 から 3 なら今の状態を種類で選んで撮りトークンを書いて DD_OK。4 以上は E_INVALIDARG
///   (d3d7sb.golden の sb-c4)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先の検査で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn create_state_block(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::CreateStateBlock";
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    if kind >= 4 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let captured = capture_states(&dev.states, kind);
    dev.state_blocks.push(Some(super::super::StateBlock(kind, captured)));
    let token = u32::try_from(dev.state_blocks.len()).unwrap_or(0);
    write_out(ctx, API, out, &token.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice7::ApplyStateBlock。ブロックの状態を装置に戻す。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`。トークン 0 や割り当てたことのない
///   トークンは実機でクラッシュするので `End`
/// - 後: 生きているブロックなら録られたステートを装置に書いて DD_OK。消されたブロックは何もせず DD_OK
///   (d3d7sb.golden の sb-delapp2)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn apply_state_block(ctx: &mut Ctx<'_, '_, Ddraw>, (this, token): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ApplyStateBlock";
    let index = block_index(API, token)?;
    // 先に確かめて写すものを撮ってから書く — 失敗は書き込みより前に閉じる
    let pairs = match device7(ctx.dll(), API, this)?.state_blocks.get(index) {
        None => return Err(unsupported(API, DdrawCase::UnallocatedStateBlock)),
        Some(None) => return Ok(Reply::Return(DD_OK)),
        Some(Some(super::super::StateBlock(_, pairs))) => pairs.clone(),
    };
    let dev = device7_mut(ctx.dll_mut(), API, this)?;
    for (st, value) in pairs.iter().copied() {
        let at = usize::try_from(st).unwrap_or(usize::MAX);
        if let Some(slot) = dev.states.get_mut(at) {
            *slot = value;
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice7::CaptureStateBlock。今の状態をブロックに撮り直す。
///
/// 種類のあるブロック (create で作った) は種類で選んで撮り直す。begin/end のブロックは
/// 録られているステートの集合を保って今の値に更新する。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`。トークン 0 や割り当てたことのない
///   トークンは `End`
/// - 後: 生きているブロックなら撮り直して DD_OK。消されたブロックは何もせず DD_OK
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn capture_state_block(ctx: &mut Ctx<'_, '_, Ddraw>, (this, token): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::CaptureStateBlock";
    let (slot, states) = block_slot(ctx.dll_mut(), API, this, token)?;
    let Some(block) = slot.as_mut() else {
        return Ok(Reply::Return(DD_OK));
    };
    if block.0 == 0 {
        // begin/end のブロック — ステートの集合を保って今の値に
        for (st, value) in &mut block.1 {
            let at = usize::try_from(*st).unwrap_or(usize::MAX);
            *value = states.get(at).copied().unwrap_or(0);
        }
    } else {
        block.1 = capture_states(states, block.0);
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice7::DeleteStateBlock。ブロックを消す。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`。トークン 0 や割り当てたことのない
///   トークンは `End`
/// - 後: 生きているブロックなら消して DD_OK。消されたブロックをもう一度消すと 0x88760834
///   (d3d7sb.golden の sb-del2)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn delete_state_block(ctx: &mut Ctx<'_, '_, Ddraw>, (this, token): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DeleteStateBlock";
    let (slot, _) = block_slot(ctx.dll_mut(), API, this, token)?;
    Ok(Reply::Return(if slot.take().is_some() { DD_OK } else { D3DERR_INVALIDSTATEBLOCK }))
}
