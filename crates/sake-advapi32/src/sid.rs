//! SID の関数。処理は [`sake_advapi32_core::sid`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Blocks, Guest};
use sake_advapi32_core::sddl::calls::{convert_string_security_descriptor_a, convert_string_security_descriptor_w};
use sake_advapi32_core::sid::convert::{Naming, convert_sid_to_string_sid_a, convert_sid_to_string_sid_w, convert_string_sid_to_sid_a, convert_string_sid_to_sid_w};
use sake_advapi32_core::sid::known::{create_well_known_sid, is_well_known_sid};
use sake_advapi32_core::sid::memory::{
    copy_sid, equal_sid, get_length_sid, get_sid_identifier_authority, get_sid_length_required, get_sid_sub_authority, get_sid_sub_authority_count, initialize_sid,
    is_valid_sid,
};
use sake_advapi32_core::sid::token::{Membership, allocate_and_initialize_sid, check_token_membership, free_sid};

use crate::Advapi32;

/// SID の関数。
pub static APIS: [Api; 20] = [
    api!(Advapi32, "AllocateAndInitializeSid", pure(blocks) allocate_and_initialize_sid),
    api!(Advapi32, "CheckTokenMembership", pure(membership) check_token_membership),
    api!(Advapi32, "ConvertSidToStringSidA", pure(naming) convert_sid_to_string_sid_a),
    api!(Advapi32, "ConvertSidToStringSidW", pure(naming) convert_sid_to_string_sid_w),
    api!(Advapi32, "ConvertStringSecurityDescriptorToSecurityDescriptorA", pure(blocks) convert_string_security_descriptor_a),
    api!(Advapi32, "ConvertStringSecurityDescriptorToSecurityDescriptorW", pure(blocks) convert_string_security_descriptor_w),
    api!(Advapi32, "ConvertStringSidToSidA", pure(naming) convert_string_sid_to_sid_a),
    api!(Advapi32, "ConvertStringSidToSidW", pure(naming) convert_string_sid_to_sid_w),
    api!(Advapi32, "CopySid", pure(guest) copy_sid),
    api!(Advapi32, "CreateWellKnownSid", pure(guest) create_well_known_sid),
    api!(Advapi32, "EqualSid", pure(guest) equal_sid),
    api!(Advapi32, "FreeSid", pure(blocks) free_sid),
    api!(Advapi32, "GetLengthSid", pure(guest) get_length_sid),
    api!(Advapi32, "GetSidIdentifierAuthority", pure(guest) get_sid_identifier_authority),
    api!(Advapi32, "GetSidLengthRequired", pure(guest) get_sid_length_required),
    api!(Advapi32, "GetSidSubAuthority", pure(guest) get_sid_sub_authority),
    api!(Advapi32, "GetSidSubAuthorityCount", pure(guest) get_sid_sub_authority_count),
    api!(Advapi32, "InitializeSid", pure(guest) initialize_sid),
    api!(Advapi32, "IsValidSid", pure(guest) is_valid_sid),
    api!(Advapi32, "IsWellKnownSid", pure(guest) is_well_known_sid),
];

/// メモリだけを触る関数が借りるもの。
pub(crate) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx, process)
}

/// 割り当てる関数が借りる、メモリとヒープ。
pub(crate) fn blocks<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> &'a mut dyn Blocks {
    ctx
}

/// 文字と SID の間の関数が借りるもの。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Naming<'a> {
    let code_page = ctx.core().code_page;
    Naming { machine: ctx, code_page }
}

/// 所属を問う関数が借りるもの。
fn membership<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Membership<'a> {
    let elevated = ctx.core().start.elevated;
    Membership { guest: guest(ctx), elevated }
}
