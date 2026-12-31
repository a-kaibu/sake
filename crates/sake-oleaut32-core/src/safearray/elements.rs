//! 放すものを持つ要素 (BSTR・オブジェクト・VARIANT) を、番地の順に一つずつ放す・写す・入れ替える。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::descriptor::{Elements, Job};
use crate::errand::{Calling, Errand, Op};
use crate::holding;
use crate::layout::Owned;
use crate::safearray::Fail;

/// 番地 `at` の語。
pub(crate) fn word_at(guest: &mut Guest<'_>, at: u32) -> Result<u32, Halt> {
    let [word] = guest.words::<1>(Va::new(at))?;
    Ok(word)
}

/// BSTR `string` の写し。NULL は NULL のまま。
pub(crate) fn text(state: &mut Calling<'_>, string: u32) -> Result<u32, Fail> {
    if string == 0 { Ok(0) } else { holding::duplicate(state, string) }
}

/// 次の要素を進め、残りの手順を積む。
pub(crate) fn step(state: &mut Calling<'_>, work: &mut Errand, elements: Elements) -> Result<(), Fail> {
    let Some((element, rest)) = elements.step() else { return Ok(()) };
    let at = element.at;
    work.next(&[Op::Elements(rest)]);
    match (element.owned, element.job) {
        (Owned::Text, Job::Drop) => {
            let string = word_at(&mut state.memory(), at)?;
            work.next(&[Op::FreeText(string)]);
        }
        (Owned::Text, Job::Replace { from }) => {
            let string = word_at(&mut state.memory(), from)?;
            let old = word_at(&mut state.memory(), at)?;
            let copy = text(state, string)?;
            let bytes = state.word.address(copy);
            state.memory().write(Va::new(at), &bytes)?;
            work.next(&[Op::FreeText(old)]);
        }
        (Owned::Object, Job::Drop) => {
            let object = word_at(&mut state.memory(), at)?;
            work.next(&[Op::Release(object)]);
        }
        (Owned::Object, Job::Replace { from }) => {
            let object = word_at(&mut state.memory(), from)?;
            let old = word_at(&mut state.memory(), at)?;
            let bytes = state.word.address(object);
            state.memory().write(Va::new(at), &bytes)?;
            work.next(&[Op::Keep(object), Op::Release(old)]);
        }
        (Owned::Variant, Job::Drop) => work.next(&[Op::Clear { at, quiet: true }]),
        (Owned::Variant, Job::Replace { from }) => holding::assign(state, work, at, from)?,
    }
    Ok(())
}
