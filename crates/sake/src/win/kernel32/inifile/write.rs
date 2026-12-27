//! 初期化ファイルへ書く関数の、読み書きの続き。

use sake_save::Save;

use crate::host::HostPath;

/// 読んだ後の続き (kome の要求から引く)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 読み終えて作った中身を書く。
    #[save(1)]
    Write {
        /// 書くファイル。
        #[save(1)]
        path: HostPath,
        /// 新しい中身。
        #[save(2)]
        data: Vec<u8>,
    },
    /// 書き終えた (答えは 1 で、最後のエラーは変えない)。
    #[save(2)]
    Done,
}
