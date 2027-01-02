//! 明示の項目の並びを一覧に入れる関数。処理は [`sake_advapi32_core::entries::calls`]。

use sake::win::api::{Api, api};
use sake_advapi32_core::entries::build::{build_explicit_access_with_name, build_trustee_with_name, build_trustee_with_sid};
use sake_advapi32_core::entries::calls::{set_entries_in_acl_a, set_entries_in_acl_w};

use crate::sid::{blocks, guest};

/// 明示の項目の関数。
pub static APIS: [Api; 8] = [
    api!(Advapi32, "SetEntriesInAclA", pure(blocks) set_entries_in_acl_a),
    api!(Advapi32, "SetEntriesInAclW", pure(blocks) set_entries_in_acl_w),
    api!(Advapi32, "BuildTrusteeWithSidA", pure(guest) build_trustee_with_sid),
    api!(Advapi32, "BuildTrusteeWithSidW", pure(guest) build_trustee_with_sid),
    api!(Advapi32, "BuildTrusteeWithNameA", pure(guest) build_trustee_with_name),
    api!(Advapi32, "BuildTrusteeWithNameW", pure(guest) build_trustee_with_name),
    api!(Advapi32, "BuildExplicitAccessWithNameA", pure(guest) build_explicit_access_with_name),
    api!(Advapi32, "BuildExplicitAccessWithNameW", pure(guest) build_explicit_access_with_name),
];
