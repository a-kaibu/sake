//! 内容を OS の層が作るファイル (`/proc` の下など) を読むための記述子の問い合わせ。

use crate::store::Store;
use crate::table::Target;
use crate::tree::{Body, Told};
use crate::{Answer, Files, Refusal};

impl<S: Store> Files<S> {
    /// 記述子 `fd` が、内容を OS の層が作るもの (`/proc/<番号>/cmdline`・`/proc/meminfo` など) を読める向きで指すなら、その中身と今の位置。
    ///
    /// # 契約
    /// - 後: そうでない記述子 (開いていないものも) は `None` @test(processes_behave_like_linux)
    #[must_use]
    pub fn told_read(&self, fd: i32) -> Option<(Told, u64)> {
        let description = self.table.description(fd).ok()?;
        let Target::Node(id) = description.target else { return None };
        let Body::Told(told) = self.tree.node(id).ok()?.body else { return None };
        let offset = u64::try_from(description.offset).ok()?;
        description.opened.access.reads().then_some((told, offset))
    }

    /// 記述子 `fd` が、内容を OS の層が作るものを指すなら、その中身。開いた向きは問わない。
    ///
    /// # 契約
    /// - 後: そうでない記述子 (開いていないものも) は `None` @test(processes_behave_like_linux)
    #[must_use]
    pub fn told(&self, fd: i32) -> Option<Told> {
        let Target::Node(id) = self.table.description(fd).ok()?.target else { return None };
        let Body::Told(told) = self.tree.node(id).ok()?.body else { return None };
        Some(told)
    }

    /// [`Files::told_read`] の記述子の位置を、読んだ `count` バイトだけ進める。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 位置は `count` だけ先 @test(processes_behave_like_linux)
    pub fn told_passed(&mut self, fd: i32, count: u64) -> Answer<()> {
        let description = self.table.description_mut(fd)?;
        description.offset = i64::try_from(count).ok().and_then(|count| description.offset.checked_add(count)).ok_or(Refusal::Invalid)?;
        Ok(())
    }

    /// 開いたものに、続きを読むための内容の写しを持たせる。開いたものが無くなれば写しも無くなる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: [`Files::kept`] は `text` @test(processes_behave_like_linux)
    pub fn keep(&mut self, fd: i32, text: Vec<u8>) -> Answer<()> {
        self.table.keep(fd, text)
    }

    /// 開いたものの持つ内容の写し。
    ///
    /// # 契約
    /// - 後: まだ持たせていなければ (開いていない記述子も) `None` @test(processes_behave_like_linux)
    #[must_use]
    pub fn kept(&self, fd: i32) -> Option<&[u8]> {
        self.table.kept(fd)
    }
}
