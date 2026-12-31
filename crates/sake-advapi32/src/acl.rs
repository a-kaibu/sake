//! アクセス制御の一覧の関数。処理は [`sake_advapi32_core::acl`]。

use sake::win::api::{Api, api};
use sake_advapi32_core::acl::calls::{
    add_access_allowed_ace, add_access_allowed_ace_ex, add_access_denied_ace, add_access_denied_ace_ex, add_ace, get_ace, get_acl_information, initialize_acl, is_valid_acl,
};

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
