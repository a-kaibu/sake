//! ファイルの内容を、記述子の向きや位置に依らずに見る口 (メモリへの対応づけ)。

use crate::open::stored;
use crate::store::Store;
use crate::table::Target;
use crate::tree::{Body, NodeId};
use crate::{Answer, Case, Failure, Files};

/// 一つの普通のファイル。閉じても名前が無くなっても、他のファイルを指すことは無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileId(pub(crate) NodeId);

impl<S: Store> Files<S> {
    /// 記述子が開いている普通のファイル。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、外の口なら `Failure::Unmeasured`
    /// - 後: 普通のファイルならその番号、ディレクトリ・リンク・パイプなら `None` @test(a_file_shows_its_contents_without_a_descriptor)
    pub fn file(&self, fd: i32) -> Answer<Option<FileId>> {
        match self.table.description(fd)?.target {
            Target::Node(id) => Ok((self.tree.node(id)?.body == Body::File).then_some(FileId(id))),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Ok(None),
            Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }

    /// 内容の長さ。
    ///
    /// # 契約
    /// - 拒む: 置き場所が調べられなければ `Refusal::Io`
    /// - 後: 内容のバイト数。もう無いファイルなら 0 @test(a_file_shows_its_contents_without_a_descriptor)
    pub fn length(&self, FileId(id): FileId) -> Answer<u64> {
        if self.tree.has(id) { self.store.size(id.content()).map_err(stored) } else { Ok(0) }
    }

    /// `at` からの内容。開き方は問わず、読んだことは何にも残らない。
    ///
    /// # 契約
    /// - 拒む: 置き場所が読めなければ `Refusal::Io`
    /// - 後: 読んだ長さ。`out` の先頭がその内容で、終わりより先か、もう無いファイルなら 0。写しが終わりの先に書いたもの ([`Files::put_back`]) があれば、内容の後に続く @test(a_file_shows_its_contents_without_a_descriptor) @test(what_is_past_the_end_stays_in_the_page)
    #[flux_rs::spec(fn(&mut Self, FileId, u64, &mut [u8]) -> Result<usize, Failure>)]
    pub fn contents(&mut self, FileId(id): FileId, at: u64, out: &mut [u8]) -> Answer<usize> {
        if self.tree.has(id) { self.store.shown(id.content(), at, out).map_err(stored) } else { Ok(0) }
    }
}
