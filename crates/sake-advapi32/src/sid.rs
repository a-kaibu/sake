//! SID の関数。処理は [`sake_advapi32_core::sid`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Blocks, Guest, ended};
use sake_advapi32_core::sid::convert::{Naming, convert_sid_to_string_sid_a, convert_sid_to_string_sid_w, convert_string_sid_to_sid_a, convert_string_sid_to_sid_w};
use sake_advapi32_core::sid::known::{create_well_known_sid, is_well_known_sid};
use sake_advapi32_core::sid::memory::{
    self, copy_sid, equal_sid, get_length_sid, get_sid_identifier_authority, get_sid_length_required, get_sid_sub_authority, get_sid_sub_authority_count, initialize_sid,
    is_valid_sid,
};
use sake_advapi32_core::sid::token::{Membership, allocate_and_initialize_sid, check_token_membership, free_sid};

use crate::Advapi32;

/// SID の関数。
pub static APIS: [Api; 18] = [
    api!(Advapi32, "AllocateAndInitializeSid", pure(blocks) allocate_and_initialize_sid),
    api!(Advapi32, "CheckTokenMembership", pure(membership) check_token_membership),
    api!(Advapi32, "ConvertSidToStringSidA", pure(naming) convert_sid_to_string_sid_a),
    api!(Advapi32, "ConvertSidToStringSidW", pure(naming) convert_sid_to_string_sid_w),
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
fn blocks<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> &'a mut dyn Blocks {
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

/// 番地 `sid` の正しい SID のバイト ([`memory::read_valid`])。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 全てを読めて正しい SID ならそのバイト、そうでなければ (NULL も) `None` @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Option<Vec<u8>>, End>)]
pub(crate) fn read_valid(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va) -> Result<Option<Vec<u8>>, End> {
    memory::read_valid(&mut guest(ctx), sake::win::args::Psid(sid.get())).map_err(|halt| ended("SID を読む関数", halt))
}

/// 番地 `sid` の SID の部分の数。
///
/// # 契約
/// - 拒む: 触れない番地は、部分の数の番地 (`sid` の次) の access violation の返事。kome の失敗は `End`
/// - 後: 2 バイト目の値 @test(sake::guests rawptr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<u8, Reply>, End>)]
pub(crate) fn part_count(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va) -> Result<Result<u8, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 1]>(sid.wrapping_add(1))?.map(|[count]| count))
}
