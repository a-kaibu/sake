//! IDirect3DDevice7 の状態ブロック — Begin/End の録画と Create/Apply/Capture/Delete。
//!
//! 実機 (RGB エミュレーション) の規則 (guest/d3d7sb.golden):
//! - トークンは 1 からの連番で、begin/end と create が同じ番号を分け合う
//! - 録画の間は SetRenderState が装置に効かずブロックにだけ録られる
//! - apply は録られたステートだけを戻し、録っていないステートは触らない
//! - create/capture は種類で選ぶ — 1 (ALL) は全部、3 (VERTEX) は頂点の系、2 (PIXEL) はそれ以外
//! - 消したトークンの apply は何もせず DD_OK、もう一度消すと 0x88760834
//! - 割り当てたことのないトークンの apply は実機でクラッシュする — ここでは扱わない使い方として終わる

use sake_num::Clamped;
use sake_winapi::args::{ComObject, StateBlockNumber, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::broken;
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_INBEGINSTATEBLOCK, D3DERR_INVALIDSTATEBLOCK, D3DERR_NOTINBEGINSTATEBLOCK, DD_OK, E_INVALIDARG};
use crate::devices::Rasterizer;
use crate::held::StateBlock;
use crate::objects::Table;
use crate::states::state_default;

/// 頂点の系のレンダーステート — create/capture の VERTEX (3) に入る。
/// ambient (139) が VERTEX に入り PIXEL に入らないことは実機で確かめた (sb-capvres/sb-capres)。
/// 他は DirectX 7 のドキュメントの頂点処理の系 (照明・材料) で、測定はまだ無い。
const fn is_vertex_state(state: u32) -> bool {
    matches!(state, 29 | 32 | 137 | 139 | 140 | 141 | 145 | 146 | 147 | 148)
}

/// 種類で選んだステートを装置から撮る — 1 (ALL) は全部、3 (VERTEX) は頂点の系、
/// 2 (PIXEL) はそれ以外。0 はどれにも合わず空になる (種類 0 の create は実機も DD_OK)。
fn capture_states(states: &[u32; 256], kind: u32) -> Vec<(u32, u32)> {
    let mut pairs = Vec::new();
    for (index, value) in states.iter().enumerate() {
        if state_default(Rasterizer::Rgb, index).is_none() {
            continue;
        }
        let st = u32::clamped(index);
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

/// トークンを配列の番号に引く — 0 は実機でクラッシュするので扱わない。
fn block_index(token: u32) -> Result<usize, Halt> {
    if token == 0 {
        return Err(Halt::Refused(DdrawCase::StateBlockTokenZero.into()));
    }
    Ok(usize::clamped(token.saturating_sub(1)))
}

/// 装置 `this` のトークン `token` のブロックの場所と、装置の今のレンダーステート。
fn block_slot(table: &mut Table, this: ComObject, token: StateBlockNumber) -> Result<(&mut Option<StateBlock>, &[u32; 256]), Halt> {
    let index = block_index(token.0)?;
    let device = table.device7_mut(this.0)?;
    let slot = device.state_blocks.get_mut(index).ok_or(Halt::Refused(DdrawCase::UnallocatedStateBlock.into()))?;
    Ok((slot, &device.states))
}

/// レンダーステートの録画を始める。
///
/// # Errors
///
/// 装置でなければ扱わない使い方。
pub fn begin_state_block(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let device = state.table.device7_mut(this.0)?;
    if device.recording.is_some() {
        return Ok(Answer::new(D3DERR_INBEGINSTATEBLOCK));
    }
    device.recording = Some(Vec::new());
    Ok(Answer::new(DD_OK))
}

/// 装置 `this` に状態の塊 `block` を足し、その番号を `out` に書いて DD_OK。
fn keep(state: &mut Surfaces<'_>, this: ComObject, block: StateBlock, out: Va) -> Result<Answer, Halt> {
    let blocks = &mut state.table.device7_mut(this.0)?.state_blocks;
    blocks.push(Some(block));
    let token = u32::try_from(blocks.len()).map_err(|_| broken("状態の塊の数"))?;
    state.put(out, &token.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// 録画を終えてトークンを出す。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn end_state_block(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(recorded) = state.table.device7_mut(this.0)?.recording.take() else { return Ok(Answer::new(D3DERR_NOTINBEGINSTATEBLOCK)) };
    keep(&mut state, this, StateBlock(0, recorded), out)
}

/// 今の状態を種類で選んで撮り、トークンを出す。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn create_state_block(mut state: Surfaces<'_>, (this, kind, out): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    let device = state.table.device7_mut(this.0)?;
    if kind.0 >= 4 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let captured = capture_states(&device.states, kind.0);
    keep(&mut state, this, StateBlock(kind.0, captured), out)
}

/// ブロックの状態を装置に戻す。
///
/// # Errors
///
/// 装置でないか、割り当てていないトークンなら扱わない使い方。
pub fn apply_state_block(state: Surfaces<'_>, (this, token): (ComObject, StateBlockNumber)) -> Result<Answer, Halt> {
    let (slot, _) = block_slot(state.table, this, token)?;
    let Some(StateBlock(_, pairs)) = slot.as_ref() else { return Ok(Answer::new(DD_OK)) };
    let pairs = pairs.clone();
    let device = state.table.device7_mut(this.0)?;
    for (at, value) in pairs {
        if let Some(slot) = device.states.get_mut(usize::clamped(at)) {
            *slot = value;
        }
    }
    Ok(Answer::new(DD_OK))
}

/// 今の状態をブロックに撮り直す。種類のあるブロック (create で作った) は種類で選んで撮り直し、begin/end のブロックは録られているステートの
/// 集合を保って今の値に更新する。
///
/// # Errors
///
/// 装置でないか、割り当てていないトークンなら扱わない使い方。
pub fn capture_state_block(state: Surfaces<'_>, (this, token): (ComObject, StateBlockNumber)) -> Result<Answer, Halt> {
    let (slot, states) = block_slot(state.table, this, token)?;
    let Some(block) = slot.as_mut() else { return Ok(Answer::new(DD_OK)) };
    if block.0 == 0 {
        for (at, value) in &mut block.1 {
            *value = *states.get(usize::clamped(*at)).ok_or(broken("記録したステートの番号"))?;
        }
    } else {
        block.1 = capture_states(states, block.0);
    }
    Ok(Answer::new(DD_OK))
}

/// ブロックを消す。
///
/// # Errors
///
/// 装置でないか、割り当てていないトークンなら扱わない使い方。
pub fn delete_state_block(state: Surfaces<'_>, (this, token): (ComObject, StateBlockNumber)) -> Result<Answer, Halt> {
    let (slot, _) = block_slot(state.table, this, token)?;
    Ok(Answer::new(if slot.take().is_some() { DD_OK } else { D3DERR_INVALIDSTATEBLOCK }))
}
