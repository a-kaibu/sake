//! 文字セットの関数の表と、借りる状態。処理は sake_gdi32_core::charset にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdi32_core::charset::calls::{self, Translating};

use super::Gdi;

/// 文字セットの組の関数。
pub static APIS: [Api; 1] = [
    api!(Gdi32, "TranslateCharsetInfo", narrow pure(translating) calls::translate_charset_info),
];

fn translating<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Translating<'a> {
    let process = ctx.core().process;
    let pages = ctx.core().code_page;
    let (_, _, _, env) = ctx.layers();
    Translating { pages, guest: Guest::new(env, process) }
}
