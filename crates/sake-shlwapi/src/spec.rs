//! 照合の関数の表。処理は `sake_shlwapi_core::spec::calls`。

use sake::win::api::{Api, api};
use sake_shlwapi_core::spec::calls::path_match_spec_w;

use crate::needs::guest;

/// 照合の関数。
pub static APIS: [Api; 1] = [api!(Shlwapi, "PathMatchSpecW", pure(guest) path_match_spec_w)];
