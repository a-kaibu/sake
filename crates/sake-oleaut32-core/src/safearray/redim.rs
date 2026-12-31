//! SAFEARRAY の最後の次元の作り直し (`SafeArrayRedim`)。
//!
//! 錠のかかった配列と FADF_FIXEDSIZE の配列は DISP_E_ARRAYISLOCKED。他は、データを新しい大きさの新しいブロックへ写し、増えた所は 0。記述と
//! 同じブロックのデータは、増えなければ動かさず、増えれば別のブロックへ出て FADF_CREATEVECTOR を失う。データの無い配列は、元が 0 バイト
//! のときだけ作り直せる。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SafeArrayAt;

use super::destroy::DISP_E_ARRAYISLOCKED;
use super::make::{self, E_OUTOFMEMORY};
use super::{Array, E_INVALIDARG, Fail, bounds_at};
use crate::descriptor::{Elements, Job, detached};
use crate::errand::{Calling, Errand, Op, errand};
use crate::layout::{self, Bound, CREATE_VECTOR, FIXED_SIZE, Redim, size};

/// 決まった作り直し。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Change {
    array: Array,
    /// 新しい最後の次元の範囲。
    bound: Bound,
    /// 今のデータの大きさ。
    old: u32,
    /// 新しいデータの大きさ。
    new: u32,
}

/// 番地 `array` の配列の最後の次元を、番地 `bound` の範囲にする手順を積む。落ちる要素の持つものを番地の順に放してから [`resize`]。最後のエラーは 0。
fn change(state: &mut Calling<'_>, work: &mut Errand, (array, bound): (SafeArrayAt, Va)) -> Result<(), Fail> {
    if bound.get() == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    let mut memory = state.memory();
    let array = Array::read(&mut memory, (array.at(), array.width()), E_INVALIDARG)?;
    if array.locks != 0 || array.has(FIXED_SIZE) {
        return Err(Fail::Code(DISP_E_ARRAYISLOCKED));
    }
    let wanted = bounds_at(&mut memory, bound, 1)?;
    let &[bound] = wanted.as_slice() else { return Err(Fail::Code(E_INVALIDARG)) };
    let bounds = bounds_at(&mut memory, array.bounds(), array.dims)?;
    state.machine.keep_error(WinError::SUCCESS)?;
    let after: Vec<Bound> = wanted.iter().chain(bounds.iter().skip(1)).copied().collect();
    let (Some(old), Some(new)) = (size(array.element, &bounds), size(array.element, &after)) else {
        return Err(Fail::Code(E_OUTOFMEMORY));
    };
    work.next(&[Op::Resize(Change { array, bound, old, new })]);
    if array.data != 0 && let Some(owned) = array.owned()? {
        work.next(&[Op::Elements(Elements::new(owned, array.stored(), new..old, Job::Drop))]);
    }
    Ok(())
}

/// 落ちる要素を放し終えた配列を作り直す。
pub(crate) fn resize(state: &mut Calling<'_>, change: Change) -> Result<(), Fail> {
    let Change { array, bound, old, new } = change;
    let data = match (array.data, array.has(CREATE_VECTOR)) {
        (0, _) => layout::Data::Absent,
        (_, true) => layout::Data::Beside,
        (_, false) => layout::Data::Apart,
    };
    match layout::redim(data, layout::Resize { old, new }) {
        Redim::Missing => return Err(Fail::Code(E_INVALIDARG)),
        Redim::Keep => {}
        Redim::Move => moved(state, array, old, new)?,
    }
    state.memory().write(array.bounds(), &bound.to_bytes())?;
    Ok(())
}

/// 配列 `array` の `old` バイトのデータを、`new` バイトの新しいブロックへ移す。取れなければ E_OUTOFMEMORY で、最後のエラーは、記述と同じ
/// ブロックのデータなら ERROR_NOT_ENOUGH_MEMORY、他は 0。
fn moved(state: &mut Calling<'_>, array: Array, old: u32, new: u32) -> Result<(), Fail> {
    let vector = array.has(CREATE_VECTOR);
    let Some(data) = make::block(&mut *state.machine, new)? else {
        if !vector {
            state.machine.keep_error(WinError::SUCCESS)?;
        }
        return Err(Fail::Code(E_OUTOFMEMORY));
    };
    if array.data != 0 {
        let mut memory = state.memory();
        let kept = memory.read_vec(Va::new(array.data), sake_num::host_len(old.min(new)))?;
        memory.write(Va::new(data), &kept)?;
        if vector {
            array.set_features(&mut memory, detached(array.features))?;
        } else {
            make::release(&mut *state.machine, array.data)?;
        }
    }
    array.set_data(&mut state.memory(), data)?;
    Ok(())
}

errand!(
    /// `SafeArrayRedim(配列, 新しい範囲)`。
    SafeArrayRedim((SafeArrayAt, Va)) => change
);
