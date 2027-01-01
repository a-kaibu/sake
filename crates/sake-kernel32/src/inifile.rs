//! 初期化ファイル (.ini) の関数の表。処理は [`sake_winfiles::profile`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::opening::creating;
use sake_winfiles::profile::{GetInt, GetString, WriteString};

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetPrivateProfileStringA", narrow step(creating) GetString),
    api!(Kernel32, "GetPrivateProfileIntA", narrow step(creating) GetInt),
    api!(Kernel32, "WritePrivateProfileStringA", narrow step(creating) WriteString),
];
