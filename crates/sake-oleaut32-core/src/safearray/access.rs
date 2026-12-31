//! SAFEARRAY の要素を読み書きする関数 (`SafeArrayGetElement`・`SafeArrayPutElement`)。
//!
//! - どちらも、間だけ錠をかける。かけられなければ E_UNEXPECTED で、SafeArrayGetElement はそのとき錠の数を一つ減らす。
//! - データの無い配列の要素は、添字を見ずに E_INVALIDARG。

use sake_winapi::guest::Va;
use sake_winapi::portable::SafeArrayAt;

use super::calls::MOST_LOCKS;
use super::elements::{text, word_at};
use super::{Array, E_INVALIDARG, E_UNEXPECTED, Fail};
use crate::errand::{Calling, Errand, Op, errand};
use crate::holding;
use crate::layout::Owned;

/// 配列 `array` に錠をかけ、`work` の終わりに外す手順を積む。処理が失敗しても外す。錠の数は [`MOST_LOCKS`] より少ない。
fn hold(state: &mut Calling<'_>, work: &mut Errand, array: Array) -> Result<(), Fail> {
    array.set_locks(&mut state.memory(), array.locks.saturating_add(1))?;
    work.next(&[Op::Unlock(array.at)]);
    Ok(())
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素へ、値を置く手順を積む。数は番地 `value` から写す。`value` そのものが値の BSTR は写しを
/// 作り、オブジェクトは前の値を Release してから AddRef する。VARIANT は番地 `value` から写す。
fn store(state: &mut Calling<'_>, work: &mut Errand, (array, indices, value): (SafeArrayAt, Va, Va)) -> Result<(), Fail> {
    let value = value.get();
    let array = Array::read(&mut state.memory(), (array.at(), array.width()), E_INVALIDARG)?;
    if indices.get() == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    if array.locks >= MOST_LOCKS {
        return Err(Fail::Code(E_UNEXPECTED));
    }
    let place = array.element_at(&mut state.memory(), indices.get())?;
    let Some(owned) = array.owned()? else {
        let mut memory = state.memory();
        let bytes = memory.read_vec(Va::new(value), sake_num::host_len(array.element))?;
        memory.write(place, &bytes)?;
        return Ok(());
    };
    let at = place.get();
    hold(state, work, array)?;
    match owned {
        Owned::Text => {
            let copy = text(state, value)?;
            let old = word_at(&mut state.memory(), at)?;
            work.next(&[Op::Word { at, word: copy }, Op::FreeText(old)]);
        }
        Owned::Object => {
            let old = word_at(&mut state.memory(), at)?;
            work.next(&[Op::Release(old), Op::Word { at, word: value }, Op::Keep(value)]);
        }
        Owned::Variant => holding::assign(state, work, at, value)?,
    }
    Ok(())
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素を、番地 `value` へ取る手順を積む。数は写し、BSTR は写しを作り (NULL は長さ 0 の BSTR)、
/// オブジェクトは AddRef する。VARIANT は種類を 0 にしてから写す。`value` に前からあるものは放さない。
fn load(state: &mut Calling<'_>, work: &mut Errand, (array, indices, value): (SafeArrayAt, Va, Va)) -> Result<(), Fail> {
    let value = value.get();
    let array = Array::read(&mut state.memory(), (array.at(), array.width()), E_INVALIDARG)?;
    if indices.get() == 0 || value == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    if array.locks >= MOST_LOCKS {
        array.set_locks(&mut state.memory(), array.locks.saturating_sub(1))?;
        return Err(Fail::Code(E_UNEXPECTED));
    }
    let place = array.element_at(&mut state.memory(), indices.get())?;
    let Some(owned) = array.owned()? else {
        let mut memory = state.memory();
        let bytes = memory.read_vec(place, sake_num::host_len(array.element))?;
        memory.write(Va::new(value), &bytes)?;
        return Ok(());
    };
    let from = place.get();
    hold(state, work, array)?;
    match owned {
        Owned::Text => {
            let string = word_at(&mut state.memory(), from)?;
            let copy = holding::duplicate(state, string)?;
            work.next(&[Op::Word { at: value, word: copy }]);
        }
        Owned::Object => {
            let object = word_at(&mut state.memory(), from)?;
            work.next(&[Op::Word { at: value, word: object }, Op::Keep(object)]);
        }
        Owned::Variant => work.next(&[Op::Kind { at: value, kind: 0 }, Op::Place { to: value, from }]),
    }
    Ok(())
}

errand!(
    /// `SafeArrayGetElement(配列, 添字, 値)`。
    SafeArrayGetElement((SafeArrayAt, Va, Va)) => load
);
errand!(
    /// `SafeArrayPutElement(配列, 添字, 値)`。
    SafeArrayPutElement((SafeArrayAt, Va, Va)) => store
);
