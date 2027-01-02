//! パラメーターブロック (guest/d3dxfxblock.golden)。記録した呼び出しを、同じ道を通してもう一度行う。
//!
//! 消したブロックのハンドルは、実機では解放した場所を読むので他のブロックの中身になることがある。sake は失敗を返し、
//! ハンドルを使い回さない (docs/measured/d3dx9.md)。

use sake_save::Save;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::step::Halt;

use super::parameters::{Span, overwrite, raw};
use super::script::Item;
use super::values::{done, invalid};
use super::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::Effect;
use crate::effect::written::{Placed, Record, Texture};

/// 最初のハンドル。ゲストの番地にも引数のハンドルにもならない。
const FIRST_HANDLE: u32 = 0xF000_0000;

/// 作ったブロック。
#[derive(Clone, Debug, Save)]
pub struct Block {
    pub(super) handle: u32,
    pub(super) records: Vec<Record>,
}

/// テクスチャを置くのに呼ぶもの (呼ぶ順)。
pub(super) fn place(effect: &mut Effect, texture: Texture) -> Result<Vec<Item>, Halt> {
    let hold = (texture.object != 0).then_some(Item::Hold(texture.object));
    Ok(match effect.values.place(texture).ok_or(refused(EffectCase::BrokenEffect))? {
        Placed::Same => Vec::new(),
        Placed::Recorded => hold.into_iter().collect(),
        Placed::Swapped(held) => hold.into_iter().chain((held != 0).then_some(Item::Unhold(held))).collect(),
    })
}

/// 記録の持つ参照を返す呼び出し (呼ぶ順)。
fn dropped<'a>(records: impl IntoIterator<Item = &'a Record>) -> impl Iterator<Item = Item> {
    records.into_iter().filter_map(Record::held).map(Item::Unhold)
}

/// 効果を忘れる時に、ブロックと記録の持つ参照を返す呼び出し (呼ぶ順)。
pub(super) fn released(effect: &Effect) -> Vec<Item> {
    let kept = effect.parameter_blocks.iter().flat_map(|block| &block.records);
    dropped(kept.chain(effect.values.records())).collect()
}

/// 呼ぶ順の `items` を呼んでから S_OK を答える。
pub(super) fn call(screen: &mut Screen<'_>, this: ComObject, items: Vec<Item>) -> Result<Begun, Halt> {
    if items.is_empty() {
        return Ok(done());
    }
    screen.effect(this)?.script.extend(items.into_iter().rev());
    Ok(Begun::Run { effect: this.0, answer: 0 })
}

/// ID3DXEffect::BeginParameterBlock。記録中と、Begin と End の間は失敗する。
#[derive(Debug)]
pub struct BeginParameterBlock;

impl Function for BeginParameterBlock {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        if effect.run.begun() {
            return Ok(invalid());
        }
        let Some(left) = effect.values.record() else { return Ok(invalid()) };
        call(screen, this, dropped(&left).collect())
    }
}

/// ID3DXEffect::EndParameterBlock。記録中でなければ NULL。
#[derive(Debug)]
pub struct EndParameterBlock;

impl Function for EndParameterBlock {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let Some(records) = screen.effect(this)?.values.finish() else { return Ok(Begun::Answer(0)) };
        screen.effects.blocks_made = screen.effects.blocks_made.checked_add(1).ok_or(refused(EffectCase::BrokenEffect))?;
        let handle = FIRST_HANDLE.checked_add(screen.effects.blocks_made).ok_or(refused(EffectCase::BrokenEffect))?;
        screen.effect(this)?.parameter_blocks.push(Block { handle, records });
        Ok(Begun::Answer(handle))
    }
}

/// 効果 `this` に `records` の呼び出しを行い、装置とテクスチャに呼ぶものを返す (呼ぶ順)。
fn replay(screen: &mut Screen<'_>, this: ComObject, records: Vec<Record>) -> Result<Vec<Item>, Halt> {
    let mut items = Vec::new();
    for record in records {
        match record {
            Record::Foreign { on, record } => {
                let on = ComObject(on);
                screen.borrow(this, on)?;
                items.extend(replay(screen, on, vec![*record])?);
                screen.repay()?;
            }
            Record::Words { start, end, patches } => {
                let range = sake_num::host_len(start)..sake_num::host_len(end);
                screen.effect(this)?.values.store(range, patches).ok_or(refused(EffectCase::BrokenEffect))?;
            }
            Record::Texture(texture) => items.extend(place(screen.effect(this)?, texture)?),
            Record::Text { at, text } => items.extend(screen.effect(this)?.values.text(at, text).map(|text| Item::Keep { on: Some(this.0), at, text })),
            // 記録した SetRawValue は、位置と長さを入れ替えて呼び直される。記録の中で呼び直すと、また入れ替わって覚える。
            Record::Raw { index, offset, bytes, data } => raw(screen.effect(this)?, index, Span { offset: bytes, bytes: offset }, data)?,
            Record::Overwritten(owner) => overwrite(screen.effect(this)?, owner),
        }
    }
    Ok(items)
}

/// ID3DXEffect::ApplyParameterBlock。何も記録していないブロックは失敗する。記録中なら、中身を記録する。
#[derive(Debug)]
pub struct ApplyParameterBlock;

impl Function for ApplyParameterBlock {
    type Args = (ComObject, Handle);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle)): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        let found = effect.parameter_blocks.iter().find(|block| block.handle == handle);
        let Some(records) = found.map(|block| block.records.clone()).filter(|records| !records.is_empty()) else { return Ok(invalid()) };
        let items = replay(screen, this, records)?;
        call(screen, this, items)
    }
}

/// ID3DXEffect::DeleteParameterBlock。
#[derive(Debug)]
pub struct DeleteParameterBlock;

impl Function for DeleteParameterBlock {
    type Args = (ComObject, Handle);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle)): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        let Some(at) = effect.parameter_blocks.iter().position(|block| block.handle == handle) else { return Ok(invalid()) };
        // 実機は消した場所に末尾のブロックを移す (guest/d3dxfxlost.golden)。
        let block = effect.parameter_blocks.swap_remove(at);
        call(screen, this, dropped(&block.records).collect())
    }
}
