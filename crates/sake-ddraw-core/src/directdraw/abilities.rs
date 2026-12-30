//! IDirectDraw の GetCaps と、排他でないときの表示モードの試験の答え。

use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Flags, Millis};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::caps;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_TESTFINISHED, E_INVALIDARG};

#[cfg(test)]
mod tests;
mod tables;
use tables::{CAPS_DRIVER, CAPS_HEL};

/// GetCaps。大きさの欄が 0x13c・0x16c・0x17c のいずれかでなければ E_INVALIDARG で、先に両方を確かめてから書く。両方 NULL でも
/// E_INVALIDARG (ddcaps.golden)。
///
/// # Errors
///
/// DirectDraw の本体でないか、読み書きできない引数なら扱わない使い方。
pub fn get_caps(mut state: Surfaces<'_>, (this, driver, hel): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    if driver.get() == 0 && hel.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let mut sides = Vec::new();
    for (target, table) in [(driver, CAPS_DRIVER), (hel, CAPS_HEL)] {
        if target.get() != 0 {
            let size = state.word(target)?;
            if !matches!(size, 0x13c | 0x16c | 0x17c) {
                return Ok(Answer::new(E_INVALIDARG));
            }
            sides.push((target, table, size));
        }
    }
    for (target, table, size) in sides {
        let mut out = vec![0u8; host_len(size)];
        caps::fill(&mut out, host_len(size), table);
        state.put(target, &out)?;
    }
    Ok(Answer::new(DD_OK))
}

/// IDirectDraw7::EvaluateMode。排他でないときは E_INVALIDARG で、timeout は変わらない (ddrest.golden)。
///
/// # Errors
///
/// DirectDraw の本体でないか、排他 (測っていない) なら扱わない使い方。
pub fn evaluate_mode(state: Surfaces<'_>, (this, _flags, _timeout): (ComObject, Flags, Millis)) -> Result<Answer, Halt> {
    if state.table.directdraw(this.0)?.exclusive {
        return Err(Halt::Refused(DdrawCase::ExclusiveEvaluate.into()));
    }
    Ok(Answer::new(E_INVALIDARG))
}

/// IDirectDraw7::StartModeTest。排他でないときは NULL でも旗があっても DDERR_TESTFINISHED (ddrest.golden)。
///
/// # Errors
///
/// DirectDraw の本体でないか、排他 (測っていない) なら扱わない使い方。
pub fn start_mode_test(state: Surfaces<'_>, (this, _modes, _count, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    if state.table.directdraw(this.0)?.exclusive {
        return Err(Halt::Refused(DdrawCase::ExclusiveTestMode.into()));
    }
    Ok(Answer::new(DDERR_TESTFINISHED))
}
