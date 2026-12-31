//! 明示の項目の並びを一覧に入れる関数。処理は [`sake_advapi32_core::entries::calls`]。

use sake::win::api::{Api, api};
use sake_advapi32_core::entries::calls::{set_entries_in_acl_a, set_entries_in_acl_w};

use crate::sid::blocks;

/// 明示の項目の関数。
pub static APIS: [Api; 2] = [api!(Advapi32, "SetEntriesInAclA", pure(blocks) set_entries_in_acl_a), api!(Advapi32, "SetEntriesInAclW", pure(blocks) set_entries_in_acl_w)];
