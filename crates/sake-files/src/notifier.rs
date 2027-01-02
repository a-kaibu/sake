//! ファイルの見張り (inotify) の記述子。知らせの列は OS の層が持ち、ここは読めるかと、見張る相手を引く。

use crate::Links;
use crate::path::Path;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::tree::READ;
use crate::{Answer, FileId, Files, Refusal};

/// 見張りの列の、今の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filled {
    /// 読める知らせがある。
    pub readable: bool,
    /// 前に伝えてから、知らせが増えた。
    pub arrived: bool,
}

/// 見張る名前の引き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sought {
    /// 最後のシンボリックリンクをたどる。
    pub follow: Links,
    /// ディレクトリでなければ断る。
    pub only_directory: bool,
}

impl<S: Store> Files<S> {
    /// 見張りを、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 記述子と、見張りの番号。読める知らせは無い @test(sake_files::notice::tests::a_notifier_is_readable_when_filled)
    pub fn notifier_open(&mut self, status: Status, close_on_exec: bool) -> Answer<(i32, u64)> {
        self.table.notifier(status, close_on_exec)
    }

    /// 記述子の指す見張りの番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、見張りでなければ `Refusal::Invalid`
    /// - 後: 開いたときの番号 @test(sake_files::notice::tests::a_notifier_is_readable_when_filled)
    pub fn notifier_of(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Notifier(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::Invalid.into()),
        }
    }

    /// 開いている見張りの全て。閉じた見張りは並ばない。
    ///
    /// # 契約
    /// - 後: どの記述子も指していない見張りは無い @test(sake_files::notice::tests::a_notifier_is_readable_when_filled)
    #[must_use]
    pub fn notifiers(&self) -> Vec<u64> {
        self.table.notifiers()
    }

    /// 見張り `id` の列の様子を伝える。
    ///
    /// # 契約
    /// - 後: `select`・`poll`・`epoll` は `filled` の通りに答える @test(sake_files::notice::tests::a_notifier_is_readable_when_filled)
    pub fn notifier_filled(&mut self, id: u64, Filled { readable, arrived }: Filled) {
        self.table.fill_notifier(id, readable, arrived);
    }

    /// 名前の指す、見張るもの。読む権限が要る。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれないか、`only_directory` でディレクトリでなければ `Refusal::NotDirectory`、読めなければ `Refusal::Denied`
    /// - 後: 名前のもの @test(sake_files::notice::tests::only_a_readable_file_is_watched)
    pub fn watchable_file(&mut self, path: Path<'_>, Sought { follow, only_directory }: Sought) -> Answer<FileId> {
        let id = self.existing(path, follow)?.node;
        if only_directory && !self.tree.is_directory(id)? {
            return Err(Refusal::NotDirectory.into());
        }
        self.tree.permit(id, self.own, READ)?;
        Ok(FileId(id))
    }
}
