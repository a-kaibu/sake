//! プロセスの増減と名前空間の表を、ファイルの側へ合わせる。

use sake_files::store::Store;
use sake_files::{Answer, Process};
use sake_linux_core::userns::table::Fork;

use super::{Disk, SYSTEM};

impl<S: Store> Disk<S> {
    /// 今のプロセスを写した、番号 `child` のプロセスのファイルを作り、`/proc` に見せる。
    ///
    /// # 契約
    /// - 拒む: もう居る番号なら内部の食い違い
    /// - 後: 子は親と同じ開いたものを分け合い、`/proc/<番号>` がある @test(processes_behave_like_linux)
    pub(crate) fn fork(&mut self, parent: u32, child: u32) -> Answer<()> {
        self.files.fork(Process(child))?;
        self.files.reveal(Process(child), SYSTEM)?;
        self.users.fork(Fork { parent, child });
        self.settle_user(child)
    }

    /// 終わったプロセス `process` を `/proc` と名前空間の表から除く。
    ///
    /// # 契約
    /// - 拒む: [`Files::forget`] と同じ
    /// - 後: `/proc/<番号>` は無い @test(processes_behave_like_linux)
    pub(crate) fn forget(&mut self, process: u32) -> Answer<()> {
        self.users.forget(process);
        self.files.forget(Process(process))
    }

    /// 名前空間の表の通りに、プロセス `process` の許しの判断と `/proc/<番号>/ns/user` を合わせる。
    ///
    /// # 契約
    /// - 後: 始めの名前空間のプロセスは何もしない @test(processes_behave_like_linux)
    pub(crate) fn settle_user(&mut self, process: u32) -> Answer<()> {
        let Some(number) = self.users.number(process) else { return Ok(()) };
        let overridden = self.users.overridden(process).map(|held| sake_files::Identity { user: held.user.number(), group: held.group.number() });
        self.files.join_user_namespace(Process(process), number, overridden, SYSTEM)
    }

    /// 全てのプロセスを、名前空間の表の通りに合わせる (対応を書くと、同じ名前空間のプロセスの許しが変わる)。
    ///
    /// # 契約
    /// - 後: 終わったプロセスは飛ばす @test(processes_behave_like_linux)
    pub(crate) fn settle_users(&mut self) -> Answer<()> {
        let members: Vec<u32> = self.users.members().collect();
        for process in members {
            if self.files.holdings(Process(process)).is_some() {
                self.settle_user(process)?;
            }
        }
        Ok(())
    }
}
