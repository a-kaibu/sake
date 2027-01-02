//! 進みを知らせるファイルの写し (kernel32 の `CopyFileExA`・`CopyFileExW`)。処理は [`sake_winfiles::copying`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::copyex::copying;
use sake_winfiles::copying::CopyFileEx;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CopyFileExA", narrow step(copying) CopyFileEx<false>),
    api!(Kernel32, "CopyFileExW", narrow step(copying) CopyFileEx<true>),
];
