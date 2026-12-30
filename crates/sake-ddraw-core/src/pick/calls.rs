//! IDirect3DDevice::GetPickRecords。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::answer;
use crate::borrow::Surfaces;
use crate::codes::DD_OK;

/// 直前の Pick で覚えた三角形の数を書き、全てが入る大きさがあれば記録も書く。
///
/// # Errors
///
/// 版の古い装置でないか、読み書きできない引数なら扱わない使い方。
pub fn get_pick_records(mut state: Surfaces<'_>, (this, count, records): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let found = state.table.early_of(this.0)?.picked.clone();
    let room = state.word(count)?;
    let (total, bytes) = answer(&found, room);
    state.put_words(count, &[total])?;
    if records.get() != 0 && !bytes.is_empty() {
        state.put(records, &bytes)?;
    }
    Ok(Answer::new(DD_OK))
}

#[cfg(test)]
mod tests;
