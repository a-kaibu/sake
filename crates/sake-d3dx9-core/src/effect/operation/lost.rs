//! OnLostDevice が持っているテクスチャを調べる (guest/d3dxfxlost.golden)。
//!
//! 引数の値、パラメーターブロックの記録、記録の途中の順に GetLevelDesc(0) を聞き、D3DPOOL_DEFAULT のものを手放して NULL にする。
//! 種類は聞かず、GetLevelDesc が失敗したものは持ち続ける。

use sake_save::Save;
use sake_winapi::step::Halt;

use super::script::Item;
use super::{EffectCase, Sort, refused};
use crate::effect::Effect;
use crate::effect::written::{Record, Texture};

/// D3DPOOL_DEFAULT。
const DEFAULT_POOL: u32 = 0;
/// D3DSURFACE_DESC と D3DVOLUME_DESC の Pool の語。
const POOL_WORD: usize = 3;

/// テクスチャの参照を持っている場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Holder {
    /// 引数の値の語。
    Value {
        /// 値の語の場所。
        at: u32,
    },
    /// パラメーターブロックの記録。
    Block {
        /// ブロックのハンドル。
        handle: u32,
        /// ブロックの中の記録の番号。
        record: u32,
    },
    /// 終えていない、かやめた記録。
    Recording {
        /// 記録の番号。
        record: u32,
    },
}

impl Record {
    /// 持っているテクスチャの参照を手放したことにする。
    fn forget(&mut self) {
        match self {
            Self::Texture(Texture { object, .. }) => *object = 0,
            Self::Foreign { record, .. } => record.forget(),
            Self::Words { .. } | Self::Text { .. } | Self::Raw { .. } | Self::Overwritten(_) => {}
        }
    }
}

/// `records` の持つテクスチャを、`holder` で場所を名付けて並べる。
fn recorded(records: &[Record], holder: impl Fn(u32) -> Holder, items: &mut Vec<Item>) {
    for (record, found) in (0..).zip(records) {
        if let Some(object) = found.held() {
            items.push(Item::Inspect { holder: holder(record), object });
        }
    }
}

/// 調べる呼び出し (呼ぶ順)。
pub(super) fn inspections(effect: &Effect) -> Result<Vec<Item>, Halt> {
    let mut items = Vec::new();
    for (index, parameter) in (0..).zip(&effect.table.parameters) {
        if effect.table.sort(index) != Sort::Texture {
            continue;
        }
        effect.untouched(index)?;
        let object = effect.values.all().get(sake_num::host_len(parameter.at)).copied().ok_or(refused(EffectCase::BrokenEffect))?;
        if object != 0 {
            items.push(Item::Inspect { holder: Holder::Value { at: parameter.at }, object });
        }
    }
    for block in &effect.parameter_blocks {
        let handle = block.handle;
        recorded(&block.records, |record| Holder::Block { handle, record }, &mut items);
    }
    recorded(effect.values.records(), |record| Holder::Recording { record }, &mut items);
    Ok(items)
}

/// `holder` のテクスチャの記録。
fn record(effect: &mut Effect, holder: Holder) -> Option<&mut Record> {
    match holder {
        Holder::Value { .. } => None,
        Holder::Block { handle, record } => {
            let block = effect.parameter_blocks.iter_mut().find(|block| block.handle == handle)?;
            block.records.get_mut(sake_num::host_len(record))
        }
        Holder::Recording { record } => effect.values.records_mut().get_mut(sake_num::host_len(record)),
    }
}

/// GetLevelDesc の戻り値と書かれた中身を受け取り、D3DPOOL_DEFAULT なら手放す。
pub(super) fn inspected(effect: &mut Effect, holder: Holder, object: u32, result: u32, desc: &[u8]) -> Option<()> {
    if result.cast_signed() < 0 {
        return Some(());
    }
    let (words, _) = desc.as_chunks::<4>();
    if u32::from_le_bytes(*words.get(POOL_WORD)?) != DEFAULT_POOL {
        return Some(());
    }
    match holder {
        Holder::Value { at } => effect.values.forget(at)?,
        Holder::Block { .. } | Holder::Recording { .. } => record(effect, holder)?.forget(),
    }
    effect.script.push(Item::Unhold(object));
    Some(())
}
