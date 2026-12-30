//! ハードリンクとシンボリックリンク (kernel32 の `CreateHardLinkA`・`CreateSymbolicLinkA` と W 版)。処理は
//! [`sake_winfiles::relocating::linking`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::relocating::relocating;
use sake_winfiles::relocating::linking;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateHardLinkA", narrow pure(relocating) linking::create_hard_link_a),
    api!(Kernel32, "CreateHardLinkW", narrow pure(relocating) linking::create_hard_link_w),
    api!(Kernel32, "CreateSymbolicLinkA", narrow pure(relocating) linking::create_symbolic_link_a),
    api!(Kernel32, "CreateSymbolicLinkW", narrow pure(relocating) linking::create_symbolic_link_w),
];
