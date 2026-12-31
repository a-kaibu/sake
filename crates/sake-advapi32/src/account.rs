//! 名前と SID の引き合いと利用者の名前の関数。処理は [`sake_advapi32_core::account`]。

use sake::win::api::{Api, api};
use sake_advapi32_core::account::calls::{lookup_account_name_a, lookup_account_name_w, lookup_account_sid_a, lookup_account_sid_w, lookup_privilege_name_a, lookup_privilege_name_w};
use sake_advapi32_core::account::user::{get_user_name_a, get_user_name_w};

use crate::sid::{blocks, guest};

/// 名前と SID の引き合いの関数。
pub static APIS: [Api; 8] = [
    api!(Advapi32, "GetUserNameA", pure(guest) get_user_name_a, loads UserName),
    api!(Advapi32, "GetUserNameW", pure(guest) get_user_name_w, loads UserName),
    api!(Advapi32, "LookupAccountNameA", pure(blocks) lookup_account_name_a),
    api!(Advapi32, "LookupAccountNameW", pure(blocks) lookup_account_name_w),
    api!(Advapi32, "LookupAccountSidA", pure(blocks) lookup_account_sid_a),
    api!(Advapi32, "LookupAccountSidW", pure(blocks) lookup_account_sid_w),
    api!(Advapi32, "LookupPrivilegeNameA", pure(blocks) lookup_privilege_name_a),
    api!(Advapi32, "LookupPrivilegeNameW", pure(blocks) lookup_privilege_name_w),
];
