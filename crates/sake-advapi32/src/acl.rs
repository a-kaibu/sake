//! アクセス制御の一覧の関数。処理は [`sake_advapi32_core::acl`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake_advapi32_core::acl::calls::{
    add_access_allowed_ace, add_access_allowed_ace_ex, add_access_denied_ace, add_access_denied_ace_ex, add_ace, get_ace, get_acl_information, initialize_acl, is_valid_acl,
};
use sake_advapi32_core::acl::memory;

use crate::Advapi32;
use crate::sid::guest;

/// アクセス制御の一覧の関数。
pub static APIS: [Api; 9] = [
    api!(Advapi32, "AddAccessAllowedAce", pure(guest) add_access_allowed_ace),
    api!(Advapi32, "AddAccessAllowedAceEx", pure(guest) add_access_allowed_ace_ex),
    api!(Advapi32, "AddAccessDeniedAce", pure(guest) add_access_denied_ace),
    api!(Advapi32, "AddAccessDeniedAceEx", pure(guest) add_access_denied_ace_ex),
    api!(Advapi32, "AddAce", pure(guest) add_ace),
    api!(Advapi32, "GetAce", pure(guest) get_ace),
    api!(Advapi32, "GetAclInformation", pure(guest) get_acl_information),
    api!(Advapi32, "InitializeAcl", pure(guest) initialize_acl),
    api!(Advapi32, "IsValidAcl", pure(guest) is_valid_acl),
];

/// 番地 `acl` の一覧のバイト ([`memory::read_acl`])。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 頭の大きさのとおりのバイト。読めないか、頭の大きさが頭より小さければ `None` @test(sake::guests acls::the_default_host_matches_windows)
pub(crate) fn read_acl(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Va) -> Result<Option<Vec<u8>>, End> {
    memory::read_acl(&mut guest(ctx), acl).map_err(|halt| ended("一覧を読む関数", halt))
}

/// 番地 `acl` の正しい一覧のバイト ([`memory::valid_acl`])。
///
/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧は `api` の `Unsupported`、kome の失敗は `End`
/// - 後: 正しければバイト、正しくなければ (NULL も読めないものも) `None` @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
pub(super) fn valid_acl(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, acl: Va) -> Result<Option<Vec<u8>>, End> {
    memory::valid_acl(&mut guest(ctx), acl).map_err(|halt| ended(api, halt))
}
