//! メタファイルの形 (WMF か EMF か)。

use sake_save::Save;

/// メタファイルの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Format {
    /// WMF (Windows のメタファイル)。
    Windows,
    /// EMF (拡張メタファイル)。
    Enhanced,
}
