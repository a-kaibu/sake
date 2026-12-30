//! スレッドのエラーの情報の表の行。処理と決まりは [`sake_ole32_core::errinfo`]。

use sake::win::api::{Api, api};
use sake::win::ole32::Ole32;
use sake::win::ole32::errinfo::informed;
use sake_ole32_core::errinfo::calls::{GetErrorInfo, SetErrorInfo};

/// ole32 の輸出するエラーの情報の関数 (oleaut32 の二つと同じ)。
pub static APIS: [Api; 2] = [
    api!(Ole32, "GetErrorInfo", narrow step(informed::<Ole32>) GetErrorInfo),
    api!(Ole32, "SetErrorInfo", narrow step(informed::<Ole32>) SetErrorInfo),
];
