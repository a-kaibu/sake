//! SAFEARRAY を写す関数。
//!
//! - SafeArrayCopy は、記述の前の 16 バイト・次元・要素の大きさ・範囲を写した新しい配列を作る。旗は型と要素の旗だけが残り、錠は 0。写せない
//!   要素が在れば、作りかけの配列を放して NULL を書く。
//! - SafeArrayCopyData は、次元の数と各次元の数だけを確かめ、型も下限も見ない。前の要素の持つものは、一つずつ入れ替えながら放す。

use sake_winapi::guest::Va;
use sake_winapi::portable::{SafeArrayAt, WordOut};
use sake_winapi::step::Halt;

use super::make::{self, E_OUTOFMEMORY};
use super::{Array, E_INVALIDARG, Fail, after, bounds_at, destroy};
use crate::cases::Oleaut32Case;
use crate::descriptor::{Elements, HIDDEN, Job, whole_len};
use crate::errand::{Calling, Errand, Op, errand};
use crate::layout::{Owned, copied, size};

/// 番地 `array` の配列の写しを作り、その番地を `out` へ書く手順を積む。NULL の配列は NULL を書く。
pub(crate) fn duplicate(state: &mut Calling<'_>, work: &mut Errand, array: u32, out: Va) -> Result<(), Fail> {
    let empty = state.word.address(0);
    state.memory().write(out, &empty)?;
    if array == 0 {
        return Ok(());
    }
    let twin = twin(state, array)?;
    work.next(&[Op::Made { array: twin.to.at, out: out.get() }]);
    fill(state, work, twin)
}

/// 持つもののない要素の配列 `array` の写し。NULL (Windows が落ちる) と、文字列やオブジェクトを持つ配列は `Refused`。
pub(crate) fn plain(state: &mut Calling<'_>, array: u32) -> Result<u32, Fail> {
    let shape = || Fail::Halt(Halt::Refused(Oleaut32Case::ByteArrayShape.into()));
    if array == 0 {
        return Err(shape());
    }
    let word = state.word;
    let described = Array::read(&mut state.memory(), (Va::new(array), word), E_INVALIDARG)?;
    if described.owned()?.is_some() {
        return Err(shape());
    }
    let twin = twin(state, array)?;
    whole(state, twin)?;
    Ok(twin.to.at)
}

/// 要素をまだ写していない、配列とその写し。
#[derive(Debug, Clone, Copy)]
struct Twin {
    /// 元の配列。
    from: Array,
    /// 写し。
    to: Array,
    /// 要素の持つ、放すもの。
    owned: Option<Owned>,
    /// データのバイト数。
    bytes: u32,
}

/// 番地 `array` の配列と同じ形で、データが 0 の配列。
fn twin(state: &mut Calling<'_>, array: u32) -> Result<Twin, Fail> {
    let word = state.word;
    let mut memory = state.memory();
    let from = Array::read(&mut memory, (Va::new(array), word), E_INVALIDARG)?;
    let owned = from.owned()?;
    let bounds = bounds_at(&mut memory, from.bounds(), from.dims)?;
    let bytes = size(from.element, &bounds).ok_or(Fail::Code(E_OUTOFMEMORY))?;
    let room = whole_len(from.dims, from.word);
    let start = make::block(&mut *state.machine, room)?.ok_or(Fail::Code(E_OUTOFMEMORY))?;
    let Some(data) = make::block(&mut *state.machine, bytes)? else {
        make::release(&mut *state.machine, start)?;
        return Err(Fail::Code(E_OUTOFMEMORY));
    };
    let mut memory = state.memory();
    let whole = memory.read_vec(Va::new(from.at.wrapping_sub(HIDDEN)), sake_num::host_len(room))?;
    memory.write(Va::new(start), &whole)?;
    let to = Array { at: after(start, HIDDEN).get(), features: copied(from.features), locks: 0, data, ..from };
    to.set_features(&mut memory, to.features)?;
    to.set_locks(&mut memory, to.locks)?;
    to.set_data(&mut memory, to.data)?;
    Ok(Twin { from, to, owned, bytes })
}

/// 全てのデータを一度に写す。
fn whole(state: &mut Calling<'_>, twin: Twin) -> Result<(), Fail> {
    if twin.bytes == 0 {
        return Ok(());
    }
    let mut memory = state.memory();
    let contents = memory.read_vec(Va::new(twin.from.data), sake_num::host_len(twin.bytes))?;
    memory.write(Va::new(twin.to.data), &contents)?;
    Ok(())
}

/// 配列の全てのデータを、写しへ写す手順を積む。数は全てを一度に、他は要素を番地の順に入れ替える。
fn fill(state: &mut Calling<'_>, work: &mut Errand, twin: Twin) -> Result<(), Fail> {
    let Some(owned) = twin.owned.filter(|_| twin.bytes != 0) else { return whole(state, twin) };
    work.next(&[Op::Elements(Elements::new(owned, twin.to.stored(), 0..twin.bytes, Job::Replace { from: twin.from.data }))]);
    Ok(())
}

/// 写しの途中で失敗した配列 `array` を放し、`out` へ NULL を書く手順を積む。写し終えた要素の持つものも放す。
pub(crate) fn discard(state: &mut Calling<'_>, work: &mut Errand, array: u32, out: u32) -> Result<(), Fail> {
    let empty = state.word.address(0);
    state.memory().write(Va::new(out), &empty)?;
    destroy::destroy(state, work, array, true)
}

/// 番地 `from` の配列のデータを、番地 `to` の配列へ写す手順を積む。NULL と、次元の数か各次元の数の違う配列は E_INVALIDARG。
fn copy_data(state: &mut Calling<'_>, work: &mut Errand, (from, to): (SafeArrayAt, SafeArrayAt)) -> Result<(), Fail> {
    let mut memory = state.memory();
    let from = Array::read(&mut memory, (from.at(), from.width()), E_INVALIDARG)?;
    let to = Array::read(&mut memory, (to.at(), to.width()), E_INVALIDARG)?;
    let (old, new) = (bounds_at(&mut memory, to.bounds(), to.dims)?, bounds_at(&mut memory, from.bounds(), from.dims)?);
    if old.len() != new.len() || old.iter().zip(&new).any(|(old, new)| old.count != new.count) {
        return Err(Fail::Code(E_INVALIDARG));
    }
    let held = from.owned()?;
    if held != to.owned()? || (held.is_some() && from.element != to.element) {
        return Err(Fail::Halt(Halt::Refused(Oleaut32Case::ElementsMismatch.into())));
    }
    let bytes = size(from.element, &new).ok_or(Fail::Code(E_INVALIDARG))?;
    fill(state, work, Twin { from, to, owned: held, bytes })
}

/// 出力が NULL なら E_INVALIDARG、他は [`duplicate`]。
fn copied_array(state: &mut Calling<'_>, work: &mut Errand, (array, out): (SafeArrayAt, WordOut)) -> Result<(), Fail> {
    if out.at().get() == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    duplicate(state, work, array.at().get(), out.at())
}

errand!(
    /// `SafeArrayCopy(配列, 出力)`。
    SafeArrayCopy((SafeArrayAt, WordOut)) => copied_array
);
errand!(
    /// `SafeArrayCopyData(元, 行き先)`。
    SafeArrayCopyData((SafeArrayAt, SafeArrayAt)) => copy_data
);
