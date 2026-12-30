//! 状態のブロック (IDirect3DStateBlock9): 記録・取り直し・適用。
//!
//! 実機 (guest/d3d9block.golden): 記録中は据えた値が装置に効かず、作ること・取り直し・適用・重ねた記録は D3DERR_INVALIDCALL。記録したブロックは
//! 触った状態だけを、種類で作ったブロックは種類の覆う状態だけを戻す。種類 0 は作れて何も覆わない。

use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{clear_value, set_value};
use crate::common::lives::{Cleanup, pin, unpin};
use crate::common::reclaim::Reclaiming;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::block::{Block, Change, Made};
use crate::d3d9::calling::{Calling, NewChild, Wanted, device, device_mut, kind, kind_mut, refused, stopped, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::making::{Making, Outcome};
use crate::d3d9::object::{Kind, Private};
use crate::d3d9::state::{Values, objects_in};

#[cfg(test)]
mod tests;

/// 実機が拒む、初めのブロックの種類 (D3DSTATEBLOCKTYPE)。
const INVALID_KIND: u32 = 4;

/// 値 `values` の持つオブジェクトを留める。
///
/// # 契約
/// - 拒む: 無いオブジェクトを持てば止まる
/// - 後: 値の持つオブジェクトの留めが一つずつ増えた @test(tests::a_block_holds_what_it_remembers)
/// - 失敗: 変えうる objects — 途中まで留めて止まる
fn keep_values(objects: &mut Table<Kind, Private>, values: &Values) -> Result<(), Halt> {
    for object in objects_in(values) {
        pin(objects, object).map_err(stopped)?;
    }
    Ok(())
}

/// ブロック `this`。
fn block(objects: &Table<Kind, Private>, this: u32) -> Result<&Block, Halt> {
    let Kind::StateBlock(block) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotStateBlock));
    };
    Ok(block)
}

/// ブロック `this` の値を `now` に取り直す。
///
/// # 契約
/// - 前: `now` は `this` の装置の今の値から作った @caller
/// - 拒む: ブロックでないか、前の値の持つオブジェクトを消せなければ止まる
/// - 後: ブロックの値は `now` で、その持つオブジェクトを留め、前の値の留めを外した @test(tests::a_block_holds_what_it_remembers)
fn replace(objects: &mut Table<Kind, Private>, this: u32, now: Values) -> Result<Cleanup<Va>, Halt> {
    keep_values(objects, &now)?;
    let Kind::StateBlock(block) = kind_mut(objects, this)? else {
        return Err(refused(D3d9Case::NotStateBlock));
    };
    let before = std::mem::replace(&mut block.values, now);
    let mut cleanup = Cleanup::default();
    for object in objects_in(&before) {
        cleanup.append(unpin(objects, object).map_err(stopped)?);
    }
    Ok(cleanup)
}

/// IDirect3DDevice9::CreateStateBlock。
pub struct CreateStateBlock;

impl Making for CreateStateBlock {
    type Args = (ComObject, ValueType, Va);

    /// IDirect3DDevice9::CreateStateBlock。
    ///
    /// # 契約
    /// - 拒む: 装置でない、4 より大きい種類、書けない出力先なら止まる
    /// - 後: 記録中は何も書かず INVALIDCALL、種類 4 は NULL を書いて INVALIDCALL、他は今の値を覚えたブロックを作る頼み @test(tests::a_block_holds_what_it_remembers) @test(tests::only_listed_kinds_make_blocks)
    fn run(state: Calling<'_>, (this, kind, out): Self::Args) -> Result<Outcome, Halt> {
        let Calling { objects, mut guest } = state;
        let now = &device(objects, this.0)?.state;
        if now.recording.is_some() {
            return Ok(Outcome::Answer(INVALIDCALL));
        }
        match kind.0 {
            ..INVALID_KIND => {}
            INVALID_KIND => {
                write_words(&mut guest, out, &[0])?;
                return Ok(Outcome::Answer(INVALIDCALL));
            }
            _ => return Err(refused(D3d9Case::BlockType)),
        }
        let block = Block::new(Made { device: this.0, kind: kind.0 }, now);
        keep_values(objects, &block.values)?;
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateStateBlock", device: this.0, kind: Wanted::Ready(Kind::StateBlock(block)) }, out))
    }
}

/// IDirect3DDevice9::BeginStateBlock。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 記録中なら INVALIDCALL で何も変わらず、他は空の記録を始めて D3D_OK @test(tests::a_recorded_block_applies_what_was_set)
pub fn begin_state_block(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let recording = &mut device_mut(state.objects, this.0)?.state.recording;
    if recording.is_some() {
        return Ok(Answer::new(INVALIDCALL));
    }
    *recording = Some(Values::new());
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::EndStateBlock。
pub struct EndStateBlock;

impl Making for EndStateBlock {
    type Args = (ComObject, Va);

    /// IDirect3DDevice9::EndStateBlock。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ止まる
    /// - 後: 記録していなければ何も書かず INVALIDCALL、他は記録した値を覚えたブロックを作る頼み。値の持つオブジェクトの留めはブロックへ移る @test(tests::a_recorded_block_applies_what_was_set)
    fn run(state: Calling<'_>, (this, out): Self::Args) -> Result<Outcome, Halt> {
        let Some(values) = device_mut(state.objects, this.0)?.state.recording.take() else {
            return Ok(Outcome::Answer(INVALIDCALL));
        };
        let kind = Kind::StateBlock(Block::recorded(this.0, values));
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::EndStateBlock", device: this.0, kind: Wanted::Ready(kind) }, out))
    }
}

/// IDirect3DStateBlock9::Capture の、答えと返すもの。
pub struct Capture;

impl Reclaiming for Capture {
    type Args = (ComObject,);
    type State<'a> = Calling<'a>;

    /// IDirect3DStateBlock9::Capture。
    ///
    /// # 契約
    /// - 拒む: ブロックでないか、前の値の持つオブジェクトを消せなければ止まる
    /// - 後: 装置が記録中なら INVALIDCALL で何も変わらず、他は [`Block::captured`] の値を覚えて D3D_OK @test(tests::a_block_holds_what_it_remembers)
    /// - 失敗: 変えうる objects — 途中まで留めて止まる
    fn run(state: Calling<'_>, (this,): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let found = block(state.objects, this.0)?;
        let now = &device(state.objects, found.device)?.state;
        if now.recording.is_some() {
            return Ok((INVALIDCALL, Cleanup::default()));
        }
        let values = found.captured(now);
        Ok((D3D_OK, replace(state.objects, this.0, values)?))
    }
}

/// IDirect3DStateBlock9::Apply の、答えと返すもの。
pub struct Apply;

impl Reclaiming for Apply {
    type Args = (ComObject,);
    type State<'a> = Calling<'a>;

    /// IDirect3DStateBlock9::Apply。
    ///
    /// # 契約
    /// - 拒む: ブロックでないか、前の値の持つオブジェクトを消せなければ止まる
    /// - 後: 装置が記録中なら INVALIDCALL で何も変わらず、他は [`Block::applied`] の変更を全て行って D3D_OK @test(tests::a_recorded_block_applies_what_was_set)
    /// - 失敗: 変えうる objects — 途中まで据えて止まる
    fn run(state: Calling<'_>, (this,): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let found = block(state.objects, this.0)?;
        let owner = found.device;
        let now = &device(state.objects, owner)?.state;
        if now.recording.is_some() {
            return Ok((INVALIDCALL, Cleanup::default()));
        }
        let mut cleanup = Cleanup::default();
        for change in found.applied(now) {
            cleanup.append(match change {
                Change::Set(key, words) => set_value(state.objects, owner, key, words)?,
                Change::Clear(key) => clear_value(state.objects, owner, key)?,
            });
        }
        Ok((D3D_OK, cleanup))
    }
}
