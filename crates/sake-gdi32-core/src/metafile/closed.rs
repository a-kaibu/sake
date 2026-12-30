//! 閉じたメタファイル。

use sake_save::Save;

use super::Format;

/// 閉じたメタファイル。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Metafile {
    /// 形。
    pub format: Format,
    /// バイト列。
    pub bytes: Vec<u8>,
}
