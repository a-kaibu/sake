//! 数字の置き換えの設定を SCRIPT_CONTROL と SCRIPT_STATE へ移す ScriptApplyDigitSubstitution。
//!
//! 答えは Windows 実機 (guest/uspitem.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::digits::{Setting, Words, applied};

use crate::memory::{read_unit, read_word, write_units, write_words};
use crate::script::{E_INVALIDARG, S_OK, digit_substitution};

/// ScriptApplyDigitSubstitution: 数字の置き換えの設定を SCRIPT_CONTROL と SCRIPT_STATE に移す。
///
/// # 契約
/// - 拒む: 読めない引数、書けない出力先なら `Refused`
/// - 後: NULL の出力先は E_INVALIDARG で最後のエラーを変えない。知らない置き換え方は E_INVALIDARG で最後のエラーを 0 にする。他は、NULL の設定なら使う人のロケールの設定 ([`digit_substitution`]) を、[`applied`] で移して最後のエラーを 0 にし、S_OK @test(sake::guests uspitem::the_default_host_matches_windows)
pub fn script_apply_digit_substitution(view: &mut dyn Uniscribe, (digits, control, state): (Va, Va, Va)) -> Result<Answer, Halt> {
    const USER_DEFAULT: u32 = 0x400;
    if control.get() == 0 || state.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let [languages, code] = if digits.get() == 0 {
        digit_substitution(USER_DEFAULT, view.code_page()).ok_or(refused(Usp10Case::OtherLocale))?
    } else {
        let second = digits.get().checked_add(4).ok_or(refused(Usp10Case::UnreadableArgs))?;
        [read_word(view, digits.get())?, read_word(view, second)?]
    };
    let old = (read_word(view, control.get())?, read_unit(view, state.get())?);
    let Some(Words { control: word, state: half }) = applied(Setting { languages, code }, Words { control: old.0, state: old.1 }) else {
        return Ok(cleared(E_INVALIDARG));
    };
    write_words(view, control.get(), &[word])?;
    write_units(view, state.get(), &[half])?;
    Ok(cleared(S_OK))
}
