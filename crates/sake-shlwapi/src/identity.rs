//! Windows の種類を答える関数の表 (序数 437 の `IsOS` と `DllGetVersion`)。処理は `sake_shlwapi_core::identity`。

use sake::win::api::{Api, api};

use sake_shlwapi_core::identity::{dll_get_version, is_os};

use crate::needs::{asked, guest};

/// 種類を答える関数。
pub static APIS: [Api; 2] = [
    api!(Shlwapi, "DllGetVersion", narrow pure(guest) dll_get_version),
    api!(Shlwapi, "IsOS", narrow pure(asked) is_os),
];
