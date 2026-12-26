//! 並べ方の表を読んだか。

use sake_save::Save;

/// 並べ方の準備 (プロセスで最初の CompareStringA が最後のエラーを 0 にする、guest/krkrboot.golden の compare.same)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Sorting {
    /// まだ比べていない。
    #[default]
    #[save(1)]
    Unready,
    /// 一度比べた。
    #[save(2)]
    Ready,
}
