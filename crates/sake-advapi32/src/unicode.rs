//! `IsTextUnicode`。処理は [`sake_advapi32_core::unicode`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::unicode::{Reader, is_text_unicode};

use super::Advapi32;

pub(super) static APIS: [Api; 1] = [api!(Advapi32, "IsTextUnicode", pure(reader) is_text_unicode)];

/// 呼んだプログラムのメモリと、機械の ANSI コードページ。
fn reader<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Reader<'a> {
    let process = ctx.process();
    let code_page = ctx.core().code_page;
    let (_, _, _, env) = ctx.layers();
    Reader { guest: Guest::new(env, process), code_page }
}
