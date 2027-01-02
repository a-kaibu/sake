//! 初期化ファイル (.ini) の関数の表。処理は [`sake_winfiles::profile`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::opening::creating;
use sake_winfiles::profile::{GetIntA, GetIntW, GetSectionNamesA, GetSectionNamesW, GetStringA, GetStringW, WriteStringA, WriteStringW};

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "GetPrivateProfileStringA", step(creating) GetStringA),
    api!(Kernel32, "GetPrivateProfileStringW", step(creating) GetStringW),
    api!(Kernel32, "GetPrivateProfileSectionNamesA", step(creating) GetSectionNamesA),
    api!(Kernel32, "GetPrivateProfileSectionNamesW", step(creating) GetSectionNamesW),
    api!(Kernel32, "GetPrivateProfileIntA", step(creating) GetIntA),
    api!(Kernel32, "GetPrivateProfileIntW", step(creating) GetIntW),
    api!(Kernel32, "WritePrivateProfileStringA", step(creating) WriteStringA),
    api!(Kernel32, "WritePrivateProfileStringW", step(creating) WriteStringW),
];
