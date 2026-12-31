//! ファイバーごとの記憶域の番号の確保と、値の読み書き (`FlsAlloc`・`FlsGetValue`・`FlsGetValue2`・`FlsSetValue`)。
//! `FlsFree` は後始末の関数を呼ぶので、呼び出しの側にある。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Index as Raw;
use sake_winapi::error::WinError;
use sake_winapi::portable::{CodeAt, LongPtr};
use sake_winapi::step::{Answer, Halt};

use super::{Exhausted, Fls, Index, Named};
use crate::cases::Kernel32Case;
use crate::word::{FALSE, TRUE};

/// 記憶域の関数の触る所。
pub trait FiberSlots {
    /// 番号と値。
    fn fls(&mut self) -> &mut Fls<ThreadId>;

    /// 呼んだスレッド。
    fn current(&self) -> ThreadId;

    /// 呼んだプロセスの値の幅が 64 ビットか。
    fn wide(&self) -> bool;
}

/// `FlsAlloc` の失敗 (FLS_OUT_OF_INDEXES)。
const OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// ゲストの番号 `raw` の指す番号。範囲の外は `None`。
///
/// # Errors
/// 番号 0 は扱わない。
pub fn slot(raw: u32) -> Result<Option<Index>, Halt> {
    match Index::named(raw) {
        Named::Zero => Err(Halt::Refused(Kernel32Case::FlsIndexZero.into())),
        Named::Slot(index) => Ok(Some(index)),
        Named::Outside => Ok(None),
    }
}

/// `FlsAlloc(lpCallback)`: 後始末の関数の番号を確保して返す。
///
/// # 契約
/// - 拒む: 最後の番号まで使った後に下が空いていれば扱わない
/// - 後: 番号。無ければ ERROR_NOT_ENOUGH_MEMORY で FLS_OUT_OF_INDEXES @test(a_value_is_read_back_from_its_thread) @test(sake::guests fls::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない使い方。
pub fn fls_alloc(state: &mut dyn FiberSlots, (callback,): (CodeAt,)) -> Result<Answer, Halt> {
    let callback = callback.at();
    match state.fls().alloc(callback.get()) {
        Ok(index) => Ok(Answer::new(index.get())),
        Err(Exhausted::ReuseAfterTop) => Err(Halt::Refused(Kernel32Case::FlsReuseAfterTop.into())),
        Err(Exhausted::Full) => Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_INDEXES)),
    }
}

/// 呼んだスレッドの番号 `raw` の値。欄が無いか範囲の外なら `None`。
fn peek(state: &mut dyn FiberSlots, raw: u32) -> Result<Option<u64>, Halt> {
    let thread = state.current();
    Ok(slot(raw)?.and_then(|index| state.fls().get(thread, index)))
}

/// 値の幅に合わせた答え。
fn valued(state: &dyn FiberSlots, error: Option<WinError>, value: u64) -> Answer {
    if state.wide() {
        return Answer::wide(error, value);
    }
    let [a, b, c, d, ..] = value.to_le_bytes();
    let low = u32::from_le_bytes([a, b, c, d]);
    match error {
        Some(error) => Answer::fail(error, low),
        None => Answer::new(low),
    }
}

/// `FlsGetValue(dwFlsIndex)`: 値を返し、最後のエラーを 0 にする。欄が無ければ ERROR_INVALID_PARAMETER で 0。
///
/// # Errors
/// 番号 0。
pub fn fls_get_value(state: &mut dyn FiberSlots, (raw,): (Raw,)) -> Result<Answer, Halt> {
    let found = peek(state, raw.0)?;
    let (error, value) = match found {
        Some(value) => (WinError::SUCCESS, value),
        None => (WinError::INVALID_PARAMETER, 0),
    };
    Ok(valued(state, Some(error), value))
}

/// `FlsGetValue2(dwFlsIndex)`: 値を返し、最後のエラーは変えない。
///
/// # Errors
/// 番号 0。
pub fn fls_get_value2(state: &mut dyn FiberSlots, (raw,): (Raw,)) -> Result<Answer, Halt> {
    let value = peek(state, raw.0)?.absent(Absent::NotFound, 0);
    Ok(valued(state, None, value))
}

/// `FlsSetValue(dwFlsIndex, lpFlsData)`: 呼んだスレッドの値を置く。範囲の外は ERROR_INVALID_PARAMETER で FALSE。
///
/// # Errors
/// 番号 0。
pub fn fls_set_value(state: &mut dyn FiberSlots, (raw, value): (Raw, LongPtr)) -> Result<Answer, Halt> {
    let Some(index) = slot(raw.0)? else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    let thread = state.current();
    state.fls().set(thread, index, value.0);
    Ok(Answer::new(TRUE))
}
