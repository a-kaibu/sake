//! 利用者とカーネルが分け合う輪 (Linux の io_uring)。記述子だけを持ち、輪の中身は OS の層が持つ。

use crate::store::Store;
use crate::table::Target;
use crate::{Answer, Files, Refusal};

impl<S: Store> Files<S> {
    /// 輪を、呼んだ利用者のものとして空いている記述子に開く。`exec` で閉じる。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 記述子と、輪の番号 @test(uring::rings_behave_like_linux)
    pub fn ring_open(&mut self) -> Answer<(i32, u64)> {
        self.table.ring(self.own.identity)
    }

    /// 記述子の指す輪の番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、輪でなければ `Refusal::NotSupported`
    /// - 後: 開いたときの番号 @test(uring::rings_behave_like_linux)
    pub fn ring_of(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Ring(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::NotSupported.into()),
        }
    }

    /// 開いている輪の全て。閉じた輪は並ばない。
    ///
    /// # 契約
    /// - 後: どの記述子も指していない輪は無い @test(uring::rings_behave_like_linux)
    #[must_use]
    pub fn rings(&self) -> Vec<u64> {
        self.table.rings()
    }
}
