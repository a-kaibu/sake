//! プロセスのトークンとなりすましの関数。処理は [`sake_advapi32_core::token::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::{Ctx, DllState};
use sake::win::step::Guest;
use sake::win::word::Word;
use sake_advapi32_core::token::calls::{
    Tokens, duplicate_token, duplicate_token_ex, get_token_information, impersonate_self, open_process_token, open_thread_token, revert_to_self,
};

use crate::Advapi32;

/// トークンの関数。
pub static APIS: [Api; 7] = [
    api!(Advapi32, "DuplicateToken", pure(tokens::<Advapi32>) duplicate_token),
    api!(Advapi32, "DuplicateTokenEx", pure(tokens::<Advapi32>) duplicate_token_ex),
    api!(Advapi32, "GetTokenInformation", pure(tokens::<Advapi32>) get_token_information),
    api!(Advapi32, "ImpersonateSelf", pure(tokens::<Advapi32>) impersonate_self),
    api!(Advapi32, "OpenProcessToken", pure(tokens::<Advapi32>) open_process_token),
    api!(Advapi32, "OpenThreadToken", pure(tokens::<Advapi32>) open_thread_token),
    api!(Advapi32, "RevertToSelf", pure(tokens::<Advapi32>) revert_to_self),
];

/// トークンの関数が借りるもの。
pub(crate) fn tokens<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> Tokens<'a> {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (process, thread) = (ctx.process(), ctx.thread());
    let (_, _, core, env) = ctx.layers();
    let elevated = core.start.elevated;
    Tokens { guest: Guest::new(env, process), threads: core, thread, elevated, word }
}
