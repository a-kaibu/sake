//! IDirect3DExecuteBuffer のロックと実行データ。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_EXECUTE_LOCKED, D3DERR_EXECUTE_NOT_LOCKED, DD_OK};
use crate::device7::broken;
use crate::objects::{Kind, Table};
use crate::scene::ExecuteBuffer;

/// D3DEXECUTEBUFFERDESC の大きさ。
pub const DESC_SIZE: u32 = 20;
/// D3DEXECUTEDATA の大きさ。
pub const DATA_SIZE: u32 = 48;
/// D3DEXECUTEBUFFERDESC の dwFlags の「lpData を指定した」。
const LPDATA: u32 = 4;

/// 扱わない実行バッファの使い方。
fn other() -> Halt {
    Halt::Refused(DdrawCase::OtherExecuteBuffer.into())
}

impl Table {
    /// 実行バッファ `this` の状態。
    ///
    /// # Errors
    ///
    /// 実行バッファでなければ扱わない使い方。
    pub fn execute_buffer(&self, this: u32) -> Result<&ExecuteBuffer, Halt> {
        match self.objects.get(&this).map(|object| &object.kind) {
            Some(Kind::ExecuteBuffer(state)) => Ok(state),
            Some(_) | None => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// [`Table::execute_buffer`] の書き換える形。
    ///
    /// # Errors
    ///
    /// 実行バッファでなければ扱わない使い方。
    pub fn execute_buffer_mut(&mut self, this: u32) -> Result<&mut ExecuteBuffer, Halt> {
        match self.objects.get_mut(&this).map(|object| &mut object.kind) {
            Some(Kind::ExecuteBuffer(state)) => Ok(state),
            Some(_) | None => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }
}

/// Lock。中身の番地と大きさを記述へ書く。重ねたロックは D3DERR_EXECUTE_LOCKED。
///
/// # Errors
///
/// 実行バッファでないか、記述の大きさが違うか、読み書きできない引数なら扱わない使い方。
pub fn lock_execute_buffer(mut state: Surfaces<'_>, (this, desc): (ComObject, Va)) -> Result<Answer, Halt> {
    let buffer = state.table.execute_buffer(this.0)?;
    let (memory, size, locked) = (buffer.memory, buffer.size, buffer.locked);
    if locked {
        return Ok(Answer::new(D3DERR_EXECUTE_LOCKED));
    }
    if state.word(desc)? != DESC_SIZE {
        return Err(other());
    }
    let after = desc.checked_add(4).ok_or(broken("desc の番地"))?;
    state.put_words(after, &[LPDATA, 0, size, memory])?;
    state.table.execute_buffer_mut(this.0)?.locked = true;
    Ok(Answer::new(DD_OK))
}

/// Unlock。ロックしていなければ D3DERR_EXECUTE_NOT_LOCKED。
///
/// # Errors
///
/// 実行バッファでなければ扱わない使い方。
pub fn unlock_execute_buffer(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let buffer = state.table.execute_buffer_mut(this.0)?;
    if !buffer.locked {
        return Ok(Answer::new(D3DERR_EXECUTE_NOT_LOCKED));
    }
    buffer.locked = false;
    Ok(Answer::new(DD_OK))
}

/// SetExecuteData。
///
/// # Errors
///
/// 実行バッファでないか、データの大きさが違うか、読めない引数なら扱わない使い方。
pub fn set_execute_data(mut state: Surfaces<'_>, (this, given): (ComObject, Va)) -> Result<Answer, Halt> {
    state.table.execute_buffer(this.0)?;
    let words: [u32; 12] = state.words(given)?;
    if words.first() != Some(&DATA_SIZE) {
        return Err(other());
    }
    state.table.execute_buffer_mut(this.0)?.data = words;
    Ok(Answer::new(DD_OK))
}

/// GetExecuteData。
///
/// # Errors
///
/// 実行バッファでないか、データの大きさが違うか、読み書きできない引数なら扱わない使い方。
pub fn get_execute_data(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = state.table.execute_buffer(this.0)?.data;
    if state.word(out)? != DATA_SIZE {
        return Err(other());
    }
    state.put_words(out, &words)?;
    Ok(Answer::new(DD_OK))
}

#[cfg(test)]
mod tests;
