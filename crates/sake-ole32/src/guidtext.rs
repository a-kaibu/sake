//! GUID と文字列の関数の表の行。処理は [`sake_ole32_core::guid::calls`]。

use sake::win::api::{Api, api};
use sake_ole32_core::guid::calls::{AllocatedText, iid_from_string, is_equal_guid, string_from_guid2};

use crate::needs::guest;

/// GUID と文字列の関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "IIDFromString", pure(guest) iid_from_string),
    api!(Ole32, "IsEqualGUID", pure(guest) is_equal_guid),
    api!(Ole32, "StringFromCLSID", step(guest) AllocatedText),
    api!(Ole32, "StringFromGUID2", pure(guest) string_from_guid2),
    api!(Ole32, "StringFromIID", step(guest) AllocatedText),
];
