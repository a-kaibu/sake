//! メモリへ写したファイル: 写したときに覚えて、`/proc/<番号>/maps` で今の名前を答える。

use crate::program::Program;
use crate::store::Store;
use core::ops::Range;

use sake_num::len64;

use crate::{Answer, Failure, FileId, Files};

/// 写したファイル一つの、今の様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapped {
    /// 根からの名前 (外れていれば ` (deleted)` が付く)。
    pub name: Vec<u8>,
    /// 番号 (inode)。
    pub inode: u64,
}

impl<S: Store> Files<S> {
    /// 名前から引いた実行ファイル `reference` を、写したファイルとして覚える。
    ///
    /// # 契約
    /// - 前: `reference` は、このファイルの木から引いてから変わっていない @caller
    /// - 後: 覚えた番号。同じ引き方は同じ番号 @test(processes_behave_like_linux)
    pub fn keep_mapped(&mut self, reference: &Program) -> Answer<u32> {
        self.tree.keep_mapped(reference)
    }

    /// 記述子 `fd` の指す普通のファイルを、写したファイルとして覚える。引いた名前の無い記述子なら `None`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 覚えた番号 @test(processes_behave_like_linux)
    pub fn keep_mapped_open(&mut self, fd: i32) -> Answer<Option<u32>> {
        let description = self.table.description_id(fd)?;
        let Some(reference) = self.tree.opening(description).cloned() else { return Ok(None) };
        self.tree.keep_mapped(&reference).map(Some)
    }

    /// 覚えた番号 `file` のファイルの内容の版。内容を変えるたびに違う値になる。
    ///
    /// # 契約
    /// - 拒む: 覚えの無い番号なら `Failure::Broken`
    /// - 後: 覚えてから内容を変えた回数 @test(sake-files::mapped a_mapped_file_keeps_showing_its_contents)
    pub fn mapped_version(&self, file: u32) -> Answer<u64> {
        Ok(self.tree.mapped_changes(file)?.1)
    }

    /// 覚えた番号 `file` のファイルの内容のうち、位置の範囲 `range` の所。名前や記述子が無くなっても読める。
    ///
    /// # 契約
    /// - 拒む: 覚えの無い番号なら `Failure::Broken`、読めなければ `Refusal::Io`
    /// - 後: ファイルの終わりより手前の内容 @test(sake-files::mapped a_mapped_file_keeps_showing_its_contents)
    /// - 失敗: 変えうる self — 読む途中で止まる
    pub fn mapped_part(&mut self, file: u32, range: Range<u64>) -> Answer<Vec<u8>> {
        let node = self.tree.mapped_changes(file)?.0;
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
        let (node, name) = self.tree.mapped_name(file)?;
        let stat = self.show(node)?;
        Ok(Mapped { name, inode: stat.number })
    }
}
