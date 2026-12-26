//! 数字の置き換えの設定を SCRIPT_CONTROL と SCRIPT_STATE へ移す ScriptApplyDigitSubstitution。
//!
//! 答えは Windows 実機 (guest/uspitem.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_usp10_core::digits::{Setting, Words, applied};

use super::Usp10;
use super::memory::{read_units, read_word, write_units, write_words};
use super::script::{E_INVALIDARG, S_OK, digit_substitution};
use crate::usp10::cases::Usp10Case;

/// 実装している関数。
pub static APIS: [Api; 1] = [
    api!(Usp10, "ScriptApplyDigitSubstitution", script_apply_digit_substitution),
];

/// ScriptApplyDigitSubstitution: 数字の置き換えの設定を SCRIPT_CONTROL と SCRIPT_STATE に移す。
///
/// # 契約
/// - 拒む: 読めない引数、書けない出力先なら `Unsupported`
/// - 後: NULL の出力先は E_INVALIDARG で最後のエラーを変えない。知らない置き換え方は E_INVALIDARG で最後のエラーを 0 にする。他は、NULL の設定なら使う人のロケールの設定 ([`digit_substitution`]) を、[`applied`] で移して最後のエラーを 0 にし、S_OK @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Va, Va, Va)) -> Result<Reply, End>)]
fn script_apply_digit_substitution(ctx: &mut Ctx<'_, '_, Usp10>, (digits, control, state): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptApplyDigitSubstitution";
    const USER_DEFAULT: u32 = 0x400;
    if control.get() == 0 || state.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let [languages, code] = if digits.get() == 0 {
        digit_substitution(USER_DEFAULT, ctx.core().code_page).ok_or(unsupported(API, Usp10Case::OtherLocale))?
    } else {
        let second = digits.get().checked_add(4).ok_or(unsupported(API, Usp10Case::UnreadableArgs))?;
        [read_word(ctx, API, digits.get())?, read_word(ctx, API, second)?]
    };
    let old = (read_word(ctx, API, control.get())?, read_units(ctx, API, state.get(), 1)?.first().copied().unwrap_or(0));
    let Some(Words { control: word, state: half }) = applied(Setting { languages, code }, Words { control: old.0, state: old.1 }) else {
        return ctx.fail(WinError::SUCCESS, E_INVALIDARG);
    };
    write_words(ctx, API, control.get(), &[word])?;
    write_units(ctx, API, state.get(), &[half])?;
    ctx.fail(WinError::SUCCESS, S_OK)
}
