//! URL の関数 (`UrlGetPart`・`UrlApplyScheme`) の表。処理は `sake_shlwapi_core::url::calls` にある。

use sake::win::api::{Api, api};
use sake_shlwapi_core::url::calls::{url_apply_scheme_a, url_apply_scheme_w, url_get_part_a, url_get_part_w};

use super::needs;

/// URL の関数。
pub static APIS: [Api; 4] = [
    api!(Shlwapi, "UrlApplySchemeA", narrow pure(needs::texts) url_apply_scheme_a),
    api!(Shlwapi, "UrlApplySchemeW", narrow pure(needs::texts) url_apply_scheme_w),
    api!(Shlwapi, "UrlGetPartA", narrow pure(needs::texts) url_get_part_a),
    api!(Shlwapi, "UrlGetPartW", narrow pure(needs::texts) url_get_part_w),
];
