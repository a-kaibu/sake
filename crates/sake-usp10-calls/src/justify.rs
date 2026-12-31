//! 幅の割り振り (ScriptJustify)。
//!
//! 答えは Windows 実機 (guest/uspmath.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::justify::{Weight, justified, weight_of};

use crate::memory::{read_steps, read_units, write_steps};
use crate::script::{E_INVALIDARG, S_OK};

sake_winapi::word_args! {
    i32, u32::cast_signed;
    /// グリフの数。
    GlyphCount,
    /// 並び全体の幅の増減。
    WidthChange,
    /// カシダの最小の幅。
    KashidaWidth,
}
sake_winapi::portable_low!(GlyphCount, WidthChange, KashidaWidth);

/// ScriptJustify: グリフの進みを、並び全体の幅を変えるように割り振る。
///
/// # 契約
/// - 拒む: 読めない引数、測っていない SCRIPT_VISATTR ([`weight_of`])、書けない出力先なら `Refused`
/// - 後: NULL の引数と 1 より少ない数は E_INVALIDARG で最後のエラーを変えない。他は [`justified`] を書いて最後のエラーを 0 にし、S_OK (カシダの最小の幅は、字と空白だけの並びでは効かない) @test(sake::guests uspmath::the_default_host_matches_windows)
pub fn script_justify(view: &mut dyn Uniscribe, (visible, steps, GlyphCount(count), WidthChange(extra), _kashida, out): (Va, Va, GlyphCount, WidthChange, KashidaWidth, Va)) -> Result<Answer, Halt> {
    if visible.get() == 0 || steps.get() == 0 || out.get() == 0 || count <= 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let visible = read_units(view, visible.get(), count.cast_unsigned())?;
    let weights = weights_of(&visible)?;
    let steps = read_steps(view, steps.get(), count.cast_unsigned())?;
    write_steps(view, out.get(), &justified(&weights, &steps, extra))?;
    Ok(cleared(S_OK))
}

/// SCRIPT_VISATTR の並び `visible` のグリフの扱い。
///
/// # 契約
/// - 拒む: [`weight_of`] の拒む語を含めば `Refused`
/// - 後: 語ごとの扱い @test(sake::guests uspmath::the_default_host_matches_windows)
pub(crate) fn weights_of(visible: &[u16]) -> Result<Vec<Weight>, Halt> {
    let mut weights = Vec::with_capacity(visible.len());
    for word in visible {
        weights.push(weight_of(*word).ok_or(refused(Usp10Case::OtherJustification))?);
    }
    Ok(weights)
}
