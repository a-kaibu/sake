//! スレッドのエラーの情報の表の行 (oleaut32 の `SetErrorInfo`・`GetErrorInfo`)。情報は ole32 が持ち、処理は
//! [`sake_ole32_core::errinfo`]。

use sake::win::api::{Api, api};
use sake::win::ole32::errinfo::informed;
use sake_ole32_core::errinfo::calls::{GetErrorInfo, SetErrorInfo};

use crate::Oleaut32;

/// エラーの情報の関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "GetErrorInfo", narrow step(informed::<Oleaut32>) GetErrorInfo),
    api!(Oleaut32, "SetErrorInfo", narrow step(informed::<Oleaut32>) SetErrorInfo),
];
