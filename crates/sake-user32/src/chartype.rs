//! 文字の種類 (IsCharAlphaA・IsCharAlphaW・IsCharAlphaNumericA・W、IsCharUpperA・W、IsCharLowerA・W) の表の行。規則は
//! [`sake_user32_core::chartype`]。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_kernel32_core::codepage::CodePage;
use sake_user32_core::chartype::calls;

use crate::User;
use crate::frame::FirstUse;

/// A の関数のコードページ。
const fn pages(ctx: &Ctx<'_, '_, User>) -> CodePage {
    ctx.core().code_page
}

const fn nothing(_: &Ctx<'_, '_, User>) {}

/// 文字の種類の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "IsCharAlphaA", pure(pages) calls::is_char_alpha_a, FirstUse::CALLED),
    row!(User32, "IsCharAlphaW", pure(nothing) calls::is_char_alpha_w, FirstUse::CALLED),
    row!(User32, "IsCharAlphaNumericA", pure(pages) calls::is_char_alpha_numeric_a, FirstUse::CALLED),
    row!(User32, "IsCharAlphaNumericW", pure(nothing) calls::is_char_alpha_numeric_w, FirstUse::CALLED),
    row!(User32, "IsCharUpperW", pure(nothing) calls::is_char_upper_w, FirstUse::CALLED),
    row!(User32, "IsCharLowerW", pure(nothing) calls::is_char_lower_w, FirstUse::CALLED),
    row!(User32, "IsCharUpperA", pure(pages) calls::is_char_upper_a, FirstUse::CALLED),
    row!(User32, "IsCharLowerA", pure(pages) calls::is_char_lower_a, FirstUse::CALLED),
];
