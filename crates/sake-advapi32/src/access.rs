//! アクセスの判定と特権の関数。処理は [`sake_advapi32_core::access::calls`] と [`sake_advapi32_core::privilege::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake::win::word::Word;
use sake_advapi32_core::access::calls::{Judging, access_check, are_all_accesses_granted, are_any_accesses_granted, map_generic_mask};
use sake_advapi32_core::privilege::calls::{Adjusting, adjust_token_privileges, lookup_privilege_value_a, lookup_privilege_value_w};

use crate::Advapi32;
use crate::sid::guest;

/// アクセスの判定と特権の関数。
pub static APIS: [Api; 7] = [
    api!(Advapi32, "AccessCheck", pure(judging) access_check),
    api!(Advapi32, "AdjustTokenPrivileges", pure(adjusting) adjust_token_privileges),
    api!(Advapi32, "AreAllAccessesGranted", pure(guest) are_all_accesses_granted),
    api!(Advapi32, "AreAnyAccessesGranted", pure(guest) are_any_accesses_granted),
    api!(Advapi32, "LookupPrivilegeValueA", pure(guest) lookup_privilege_value_a),
    api!(Advapi32, "LookupPrivilegeValueW", pure(guest) lookup_privilege_value_w),
    api!(Advapi32, "MapGenericMask", pure(guest) map_generic_mask),
];

/// 判定の関数が借りるもの。
fn judging<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Judging<'a> {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let process = ctx.process();
    let (_, _, core, env) = ctx.layers();
    Judging { guest: Guest::new(env, process), word, handles: &core.handles, elevated: core.start.elevated }
}

/// 特権を変える関数が借りるもの。
fn adjusting<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Adjusting<'a> {
    let process = ctx.process();
    let (_, _, core, env) = ctx.layers();
    Adjusting { guest: Guest::new(env, process), handles: &core.handles, elevated: core.start.elevated }
}
