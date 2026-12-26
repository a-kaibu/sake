//! キーの番号。ホストの境界 (`sake::host`) とキーの規則 (`sake-user32-core`) が同じ型で受け渡す。

use sake_save::Save;

/// 仮想キーの番号 (VK_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Vk(pub u8);

/// 走査コード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Scan {
    /// 下の 8 ビット。
    #[save(1)]
    pub code: u8,
    /// 拡張キー (0xE0 の前置き) か。
    #[save(2)]
    pub extended: bool,
}
