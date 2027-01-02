//! 進みを知らせるファイルの写し (kernel32 の `CopyFileExA`・`CopyFileExW`)。処理は [`sake_winfiles::copying`]。

use sake_winapi::args::{Ansi, Wide};
use sake::win::api::{Api, api};
use sake::win::kernel32::copyex::copying;
use sake_winfiles::copying::CopyFileEx;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CopyFileExA", narrow step(copying) CopyFileEx<Ansi>),
    api!(Kernel32, "CopyFileExW", narrow step(copying) CopyFileEx<Wide>),
];
