//! 性質の試験の模型が使う、開いたファイルが一つだけある、ヒープを持つプロセス。

#[cfg(test)]
mod tests;

use sake_host::{FileToken, FoldedPath, HostPath};
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::sync::EndKey;
use sake_num::{host_len, len64};
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, ProcessId};
use sake_winapi::step::Halt;

use super::{Act, Rework, Reworking};
use crate::files::{Access, Files, Length, Opening, Share};
use crate::seek::Seeking;
use crate::whole::Unread;

/// 開いたファイルのハンドル。
pub const FILE: Handle = Handle(4);

/// 開いたファイルの一つあるプロセス。
pub struct SoleFile {
    /// メモリとヒープ。
    pub heap: SoleHeap,
    /// 開いたファイルの表。
    pub files: Files,
    /// 開いたファイル。
    pub key: FileKey,
    /// 開いたファイルの中身。
    pub content: Vec<u8>,
    /// ファイルを裏にする写像が残っているか。
    pub mapped: bool,
    null: u64,
}

impl SoleFile {
    /// 中身が `content` のファイルを、読み書きできる [`FILE`] に開いたもの。
    #[must_use]
    pub fn new(content: Vec<u8>) -> Self {
        let mut files = Files::default();
        let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share::ALL, vanishes: false };
        let key = files.insert(FileToken(1), HostPath::new(vec!["a.exe".into()]).folded(), opening, len64(content.len()));
        SoleFile { heap: SoleHeap::new(), files, key, content, mapped: false, null: 0 }
    }

    /// 頼み `rework` を済ませた答え。
    ///
    /// # Errors
    ///
    /// 表に無いファイル。
    pub fn perform(&mut self, Rework { file, act }: Rework) -> Result<Vec<u8>, Unread> {
        if file != self.key {
            return Err(Unread::Missing);
        }
        let read = match act {
            Act::Read => return Ok(self.content.clone()),
            Act::Write(bytes) => {
                let mut content = bytes;
                self.files.seek(file, len64(content.len()));
                content.extend(self.content.iter().skip(content.len()).copied().collect::<Vec<u8>>());
                self.content = content;
                Ok(Vec::new())
            }
            Act::Resize(len) => {
                self.content.resize(host_len(len), 0);
                Ok(Vec::new())
            }
        };
        // 模型には変化を見張るものが無いので、伝える変化は捨てる。
        drop(self.files.resize(file, Length { len: len64(self.content.len()), now: 1 }));
        read
    }
}

sake_winapi::forward_memory!(SoleFile, heap);

impl Blocks for SoleFile {
    fn process(&self) -> ProcessId {
        self.heap.process()
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        self.heap.take(size, zeroed)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        self.heap.give(start)
    }

    fn size(&mut self, start: u32) -> Result<Option<u32>, Halt> {
        self.heap.size(start)
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        self.heap.keep_error(error)
    }
}

impl Seeking for SoleFile {
    fn guest(&mut self) -> Guest<'_> {
        self.heap.guest()
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        (handle == FILE).then_some(Object::File(self.key))
    }

    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn pipe_busy(&self, _: EndKey) -> bool {
        false
    }

    fn pipe_extent(&self, _: EndKey) -> Option<(u64, Result<u64, WinError>)> {
        None
    }

    fn pipe_seek(&mut self, _: EndKey, _: u64) {}

    fn pipe_sized(&mut self, _: EndKey) -> Result<(), Halt> {
        Ok(())
    }

    fn null_position(&mut self) -> &mut u64 {
        &mut self.null
    }
}

impl Reworking for SoleFile {
    fn overlapped(&self, _: FileKey) -> bool {
        false
    }

    fn mapped(&self, _: &FoldedPath) -> bool {
        self.mapped
    }
}
