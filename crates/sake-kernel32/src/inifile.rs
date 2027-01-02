//! 初期化ファイル (.ini) の関数の表。処理は [`sake_winfiles::profile`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::opening::creating;
use sake_winfiles::profile::{GetIntA, GetIntW, GetStringA, GetStringW, WriteStringA, WriteStringW};

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetPrivateProfileStringA", narrow step(creating) GetStringA),
    api!(Kernel32, "GetPrivateProfileStringW", narrow step(creating) GetStringW),
    api!(Kernel32, "GetPrivateProfileIntA", narrow step(creating) GetIntA),
    api!(Kernel32, "GetPrivateProfileIntW", narrow step(creating) GetIntW),
    api!(Kernel32, "WritePrivateProfileStringA", narrow step(creating) WriteStringA),
    api!(Kernel32, "WritePrivateProfileStringW", narrow step(creating) WriteStringW),
];
