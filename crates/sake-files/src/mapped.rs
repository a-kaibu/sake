//! メモリへ写したファイル: 写したときに覚えて、`/proc/<番号>/maps` で今の名前を答える。

use crate::program::Program;
use crate::store::Store;
use crate::table::{Access, Opened, Status, Target};
use core::ops::Range;
use std::collections::BTreeSet;

use sake_num::len64;

use crate::{Answer, Change, Failure, FileId, Files};

/// 写したファイル一つの、今の様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapped {
    /// 根からの名前 (外れていれば ` (deleted)` が付く)。
    pub name: Vec<u8>,
    /// 番号 (inode)。
    pub inode: u64,
}

impl<S: Store> Files<S> {
    /// 名前から引いた実行ファイル `reference` を読むために開き、写したファイルとして持つ。見張りには、開いて読んだと知らせる。
    ///
    /// # 契約
    /// - 前: `reference` は、このファイルの木から引いてから変わっていない @caller
    /// - 後: 覚えた番号。[`Files::unmap_except`] で手放すまで持つ @test(sake-files::mapped an_executed_file_is_closed_when_unmapped)
    pub fn keep_mapped(&mut self, reference: &Program) -> Answer<u32> {
        let node = reference.node;
        self.tree.hold(node);
        let (description, number) = self.table.map_unnamed(Target::Node(node), Opened { access: Access::Read, status: Status::NONE, written: false, kept: 0 })?;
        self.tree.opened(description, reference.clone());
        self.tree.count_changes(node);
        let reached = self.tree.reached_open(description, node)?;
        self.tree.tell(&reached, Change::Opened)?;
        self.tree.tell(&reached, Change::Accessed)?;
        Ok(number)
    }

    /// 実行のために読んで、写さずに閉じたこと (`#!` の行を読んだか、実行できなかった) を見張りに知らせる。
    ///
    /// # 契約
    /// - 前: `reference` は、このファイルの木から引いてから変わっていない @caller
    /// - 後: 開いて、読んで、閉じたと知らせる @test(sake-files::mapped an_executed_file_is_closed_when_unmapped)
    pub fn probed(&mut self, reference: &Program) -> Answer<()> {
        let reached = self.tree.about(reference.node)?;
        for change in [Change::Opened, Change::Accessed, Change::Closed { wrote: false }] {
            self.tree.tell(&reached, change)?;
        }
        Ok(())
    }

    /// 記述子 `fd` の指す普通のファイルを、写したファイルとして持つ。引いた名前の無い記述子なら `None`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 覚えた番号。記述子を閉じても、手放すまで開いたまま @test(sake-files::mapped a_mapped_file_is_closed_when_unmapped)
    pub fn keep_mapped_open(&mut self, fd: i32) -> Answer<Option<u32>> {
        let description = self.table.description_id(fd)?;
        let Some(node) = self.tree.opening(description).map(|reference| reference.node) else { return Ok(None) };
        self.tree.count_changes(node);
        self.table.map(description).map(Some)
    }

    /// 前に手放してから、新しく持った写したファイルがあるか。
    ///
    /// # 契約
    /// - 後: あれば、置けなかった対応づけの分も [`Files::unmap_except`] で手放せる @test(sake-files::mapped a_mapped_file_is_closed_when_unmapped)
    #[must_use]
    pub const fn has_fresh_mappings(&self) -> bool {
        self.table.has_fresh_mappings()
    }

    /// `live` に無い番号の写したファイルを手放す。記述子も閉じていれば、ここで閉じる。
    ///
    /// # 契約
    /// - 拒む: 閉じたファイルの内容を捨てられなければ `Refusal::Io`
    /// - 後: `live` の番号だけを持つ @test(sake-files::mapped a_mapped_file_is_closed_when_unmapped)
    pub fn unmap_except(&mut self, live: &BTreeSet<u32>) -> Answer<()> {
        for ended in self.table.unmap_except(live)? {
            self.ended(ended)?;
        }
        Ok(())
    }

    /// 覚えた番号 `file` のファイルの内容の版。内容を変えるたびに違う値になる。
    ///
    /// # 契約
    /// - 拒む: 覚えの無い番号なら `Failure::Broken`
    /// - 後: 覚えてから内容を変えた回数 @test(sake-files::mapped a_mapped_file_keeps_showing_its_contents)
    pub fn mapped_version(&self, file: u32) -> Answer<u64> {
        Ok(self.tree.mapped_changes(self.table.mapping(file)?)?.1)
    }

    /// 覚えた番号 `file` のファイルの内容のうち、位置の範囲 `range` の所。名前や記述子が無くなっても読める。
    ///
    /// # 契約
    /// - 拒む: 覚えの無い番号なら `Failure::Broken`、読めなければ `Refusal::Io`
    /// - 後: ファイルの終わりより手前の内容 @test(sake-files::mapped a_mapped_file_keeps_showing_its_contents)
    pub fn mapped_part(&mut self, file: u32, range: Range<u64>) -> Answer<Vec<u8>> {
        let node = self.tree.mapped_changes(self.table.mapping(file)?)?.0;
        let length = self.length(FileId(node))?.min(range.end).saturating_sub(range.start);
        let mut part = vec![0; usize::try_from(length).map_err(|_| Failure::Broken("写す長さがホストの番地を超える"))?];
        let mut done = 0;
        while let Some(rest) = part.get_mut(done..).filter(|rest| !rest.is_empty()) {
            let count = self.contents(FileId(node), range.start.saturating_add(len64(done)), rest)?;
            if count == 0 {
                break;
            }
            done = done.saturating_add(count);
        }
        part.truncate(done);
        Ok(part)
    }

    /// 覚えた番号 `file` のファイルの今の様子。
    ///
    /// # 契約
    /// - 拒む: 覚えの無い番号なら `Failure::Broken`
    /// - 後: 今の名前と番号 @test(processes_behave_like_linux)
    pub fn mapped(&self, file: u32) -> Answer<Mapped> {
        let (node, name) = self.tree.mapped_name(self.table.mapping(file)?)?;
        let stat = self.show(node)?;
        Ok(Mapped { name, inode: stat.number })
    }
}
