//! SAFEARRAY を放す関数。どれも NULL は何もせず S_OK。
//!
//! - 要素の持つもの (BSTR・オブジェクト・VARIANT) は、番地の順に放す。知らない種類の VARIANT と錠のかかった配列の VARIANT は、そのまま残す。
//! - 自分のものでない配列 (FADF_AUTO・STATIC・EMBEDDED) は、データも記述も放さない。STATIC はデータを 0 で埋める。
//! - 記述と同じブロックのデータは、番地と FADF_CREATEVECTOR を消すだけ。
//! - SafeArrayDestroyDescriptor は、旗もデータも見ずに記述を放す。

use sake_num::{Absent, OrAbsent};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::portable::SafeArrayAt;
use sake_winapi::word::Word;

use super::make::{self, Heap, guest};
use super::{Array, E_INVALIDARG, Fail, S_OK, bounds_at, settled};
use crate::descriptor::{Elements, HIDDEN, Job, detached};
use crate::errand::{Calling, Errand, Op, errand};
use crate::layout::{BORROWED, CREATE_VECTOR, STATIC, size};

#[cfg(test)]
mod tests;

/// DISP_E_ARRAYISLOCKED。
pub(crate) const DISP_E_ARRAYISLOCKED: u32 = 0x8002_000D;

/// 番地 `array` の記述。
fn read(memory: &mut Guest<'_>, (array, word): (u32, Word)) -> Result<Array, Fail> {
    Array::read(memory, (Va::new(array), word), E_INVALIDARG)
}

/// 番地 `array` の、錠のかかっていない配列。NULL なら `None`。
fn unlocked(memory: &mut Guest<'_>, (array, word): (u32, Word)) -> Result<Option<Array>, Fail> {
    if array == 0 {
        return Ok(None);
    }
    let array = read(memory, (array, word))?;
    if array.locks == 0 { Ok(Some(array)) } else { Err(Fail::Code(DISP_E_ARRAYISLOCKED)) }
}

/// 番地 `array` の配列に錠がかかっているか。NULL は偽。
pub(crate) fn locked(state: &mut Calling<'_>, array: u32) -> Result<bool, Fail> {
    let word = state.word;
    Ok(array != 0 && read(&mut state.memory(), (array, word))?.locks != 0)
}

/// 番地 `array` の配列のデータを、要素の持つものと共に放し、`whole` なら自分のものの記述も放す手順を積む。
pub(crate) fn destroy(state: &mut Calling<'_>, work: &mut Errand, array: u32, whole: bool) -> Result<(), Fail> {
    let word = state.word;
    let mut memory = state.memory();
    let Some(array) = unlocked(&mut memory, (array, word))? else { return Ok(()) };
    let bounds = bounds_at(&mut memory, array.bounds(), array.dims)?;
    let bytes = if array.data == 0 { 0 } else { size(array.element, &bounds).absent(Absent::OutOfRange, u32::MAX) };
    work.next(&[Op::Finish { array, bytes, whole }]);
    if bytes != 0 && let Some(owned) = array.owned()? {
        work.next(&[Op::Elements(Elements::new(owned, array.stored(), 0..bytes, Job::Drop))]);
    }
    Ok(())
}

/// 要素を放し終えた配列 `array` の `bytes` バイトのデータを放し、`whole` なら自分のものの記述も放す。
pub(crate) fn finish(state: &mut Calling<'_>, array: Array, bytes: u32, whole: bool) -> Result<(), Fail> {
    if array.has(STATIC) && array.data != 0 {
        state.memory().write(Va::new(array.data), &vec![0; sake_num::host_len(bytes)])?;
    }
    if array.has(BORROWED) {
        return Ok(());
    }
    if array.data != 0 {
        if array.has(CREATE_VECTOR) {
            array.set_features(&mut state.memory(), detached(array.features))?;
        } else {
            make::release(&mut *state.machine, array.data)?;
        }
        array.set_data(&mut state.memory(), 0)?;
    }
    if whole {
        make::release(&mut *state.machine, array.at.wrapping_sub(HIDDEN))?;
    }
    Ok(())
}

/// 番地 `array` の配列の錠を一つ外す (錠をかけた関数の後始末)。
pub(crate) fn unlock(state: &mut Calling<'_>, array: u32) -> Result<(), Fail> {
    let word = state.word;
    let mut memory = state.memory();
    let array = read(&mut memory, (array, word))?;
    array.set_locks(&mut memory, array.locks.saturating_sub(1))?;
    Ok(())
}

/// `SafeArrayDestroyDescriptor(配列)`。記述だけを放す。
///
/// # 契約
/// - 拒む: 錠がかかっていれば DISP_E_ARRAYISLOCKED の答え
/// - 後: NULL は何も放さず S_OK、他は記述のブロックを放して S_OK @test(a_descriptor_is_freed_unless_locked)
///
/// # Errors
///
/// 触れられない番地と、ヒープのものでない記述。
pub fn safe_array_destroy_descriptor(heap: Heap<'_>, (array,): (SafeArrayAt,)) -> Result<Answer, Halt> {
    let machine = heap.machine;
    let done = (|| {
        let Some(array) = unlocked(&mut guest(machine), (array.at().get(), array.width()))? else { return Ok(S_OK) };
        make::release(machine, array.at.wrapping_sub(HIDDEN))?;
        Ok(S_OK)
    })();
    settled(done)
}

fn destroyed(state: &mut Calling<'_>, work: &mut Errand, (array,): (SafeArrayAt,)) -> Result<(), Fail> {
    destroy(state, work, array.at().get(), true)
}

fn emptied(state: &mut Calling<'_>, work: &mut Errand, (array,): (SafeArrayAt,)) -> Result<(), Fail> {
    destroy(state, work, array.at().get(), false)
}

errand!(
    /// `SafeArrayDestroy(配列)`。記述も放す。
    SafeArrayDestroy((SafeArrayAt,)) => destroyed
);
errand!(
    /// `SafeArrayDestroyData(配列)`。データだけを放す。
    SafeArrayDestroyData((SafeArrayAt,)) => emptied
);
