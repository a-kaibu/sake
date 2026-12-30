//! user32 のバイトごとの写し (OemToChar・CharToOem・CharLower・CharUpper) の表の行。規則は [`sake_user32_core::bytemap`]。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::bytemap::calls::{self, Copying};

use crate::User;
use crate::frame::FirstUse;

/// 写しの関数の借りる状態。
fn copying<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Copying<'a> {
    let pages = ctx.core().code_page;
    let (_, core, env) = ctx.parts();
    let process = core.process;
    Copying { guest: Guest::new(env, process), pages }
}

/// バイトごとの写しの関数。
pub static APIS: [Api; 12] = [
    row!(User32, "OemToCharA", pure(copying) calls::oem_to_char_a, FirstUse::CALLED),
    row!(User32, "CharToOemA", pure(copying) calls::char_to_oem_a),
    row!(User32, "OemToCharBuffA", pure(copying) calls::oem_to_char_buff_a),
    row!(User32, "CharToOemBuffA", pure(copying) calls::char_to_oem_buff_a),
    row!(User32, "CharLowerA", pure(copying) calls::char_lower_a, FirstUse::CALLED),
    row!(User32, "CharLowerBuffA", pure(copying) calls::char_lower_buff_a),
    row!(User32, "CharLowerW", pure(copying) calls::char_lower_w),
    row!(User32, "CharLowerBuffW", pure(copying) calls::char_lower_buff_w, FirstUse::CALLED),
    row!(User32, "CharUpperA", pure(copying) calls::char_upper_a, FirstUse::CALLED),
    row!(User32, "CharUpperBuffA", pure(copying) calls::char_upper_buff_a),
    row!(User32, "CharUpperW", pure(copying) calls::char_upper_w),
    row!(User32, "CharUpperBuffW", pure(copying) calls::char_upper_buff_w, FirstUse::CALLED),
];
