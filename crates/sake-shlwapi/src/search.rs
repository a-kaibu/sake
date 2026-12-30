//! 対応表を引く関数の表。処理は `sake_shlwapi_core::search`。

use sake::win::api::{Api, api};
use sake_shlwapi_core::search::sh_search_map_int;

use crate::needs::guest;

/// 対応表を引く関数。
pub static APIS: [Api; 1] = [api!(Shlwapi, "SHSearchMapInt", narrow pure(guest) sh_search_map_int)];
