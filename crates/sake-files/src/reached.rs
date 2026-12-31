//! 名前か記述子から、ものと引いた名前を得て、起きたことを知らせる。

use crate::name::Name;
use crate::notice::{Change, Entry};
use crate::path::Path;
use crate::store::Store;
use crate::table::Target;
use crate::tree::{End, NodeId, Reached};
use crate::{Answer, Files};

impl<S: Store> Files<S> {
    /// 名前の指す、在るものと、引いた名前。
    pub(crate) fn reach(&mut self, path: Path<'_>, follow: bool) -> Answer<Reached> {
        let found = self.find(path, if follow { End::Follow } else { End::Keep })?;
        self.tree.reached(&found)
    }

    /// 記述子 `fd` の指すもの `node` と、引いた名前。
    pub(crate) fn reach_open(&self, fd: i32, node: NodeId) -> Answer<Reached> {
        self.tree.reached_open(self.table.description_id(fd)?, node)
    }

    /// ディレクトリの中の名前を外して知らせる。ディレクトリでないものは、名前の数が減ることも知らせる。
    pub(crate) fn remove_entry(&mut self, parent: NodeId, name: &Name) -> Answer<()> {
        let Some(id) = self.tree.directory(parent)?.entry(name) else { return Ok(()) };
        let directory = self.tree.is_directory(id)?;
        if !directory {
            self.tree.tell_alone(id, Change::Attributes)?;
        }
        let freed = self.tree.unname(parent, name, self.rules.reading)?;
        self.tree.tell_entry(parent, name, directory, Entry::Removed);
        self.discard(freed)
    }

    /// 記述子の指すもの (名前を持つもの) に `change` が起きた。
    fn tell_open(&mut self, fd: i32, change: Change) -> Answer<()> {
        let (Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. }) = self.table.description(fd)?.target else {
            return Ok(());
        };
        let reached = self.reach_open(fd, id)?;
        self.tree.tell(&reached, change)
    }

    /// OS の層が、記述子を通して内容を読んだ (装置や端末の読み、他へ写す元) ことを知らせる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 名前を持つものなら [`Change::Accessed`] を知らせる @test(sake_files::notice::tests::reading_and_writing_are_told)
    pub fn read_through(&mut self, fd: i32) -> Answer<()> {
        self.tell_open(fd, Change::Accessed)
    }

    /// OS の層が、記述子を通して内容を書いた (装置や端末の書き込み) ことを知らせる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 名前を持つものなら [`Change::Modified`] を知らせる @test(sake_files::notice::tests::reading_and_writing_are_told)
    pub fn written_through(&mut self, fd: i32) -> Answer<()> {
        self.tell_open(fd, Change::Modified)
    }
}
