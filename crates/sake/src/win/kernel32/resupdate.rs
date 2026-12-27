//! 資源の書き換え (kernel32 の `BeginUpdateResourceA`・`UpdateResourceA`・`EndUpdateResourceA` と W 版)。
//!
//! 開いた時点のファイルの資源を覚え、`UpdateResource` はその表を変え、`EndUpdateResource` がその時のファイルを読んで資源の
//! 節を書き直した内容で置き換える ([`sake_pe::update`])。更新のハンドルは Windows と同じくプロセスのヒープの番地で、
//! CloseHandle のハンドルではない。規則は全て Windows 実機で測った (guest/upres.golden)。

use sake_ordered::BTreeMap;
use sake_pe::update::Tree;
use sake_save::Save;

use crate::host::HostPath;

/// 開いている更新。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Update {
    /// 書き直すファイル。
    pub path: HostPath,
    /// 書き直す資源の表。
    pub tree: Tree,
    /// 無い資源を消したか (以後は何も書かない)。
    pub poisoned: bool,
}

/// ファイルを読み書きする間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 開くために読んでいる。
    Begin {
        /// 書き直すファイル。
        path: HostPath,
        /// 今の資源を捨てる。
        discard: bool,
    },
    /// 書き直すために読んでいる。
    End {
        /// 書き直すファイル。
        path: HostPath,
        /// 書き直した後の資源の木。
        tree: Tree,
        /// 書き直した中身 (読み終えるまで空)。
        data: Vec<u8>,
    },
    /// 書き直した中身を書いている。
    Write,
}

/// 開いている更新と、読み書きの続き。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Updates {
    /// ハンドル (ヒープの番地) ごとの更新。
    pub open: BTreeMap<u32, Update>,
    /// 読み書きの要求ごとの続き。
    pub stages: BTreeMap<kome::IoId, Stage>,
}

impl Updates {
    /// 要求 `io` の続きを忘れる。
    pub(in crate::win) fn forget(&mut self, io: kome::IoId) {
        self.stages.remove(&io);
    }
}

