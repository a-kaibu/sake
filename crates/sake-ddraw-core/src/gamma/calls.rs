//! IDirectDrawGammaControl の表の読み出し。

use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::identity;
use crate::borrow::Surfaces;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::creation::DDSCAPS_PRIMARYSURFACE;
use crate::objects::Table;

impl Table {
    /// 面 `this` が、旗 `flags` で表を扱えるか。主面で、旗が 0 なら真 (guest/ddgamma.golden)。
    ///
    /// # Errors
    ///
    /// 面でなければ扱わない使い方。
    pub fn gamma_adjustable(&self, this: ComObject, flags: Flags) -> Result<bool, Halt> {
        Ok(self.surface(this.0)?.is(DDSCAPS_PRIMARYSURFACE) && flags.0 == 0)
    }
}

/// 主面なら、この面に SetGammaRamp で決めた表 (まだなら明るさを変えない表) を書いて DD_OK。主面でない、旗が 0 でない、NULL の出力先なら
/// E_INVALIDARG。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_gamma_ramp(mut state: Surfaces<'_>, (this, flags, out): (ComObject, Flags, Va)) -> Result<Answer, Halt> {
    if !state.table.gamma_adjustable(this, flags)? || out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let ramp = match &state.table.surface(this.0)?.gamma.ramp {
        Some(ramp) => ramp.clone(),
        None => identity(),
    };
    state.put(out, &ramp)?;
    Ok(Answer::new(DD_OK))
}
