//! ファイルのサービス: 開いているファイル、読み書きの位置、共有の条件、未完了の要求との寿命。
//!
//! 名前の解釈 (パスの書式、大文字と小文字) は Personality と記憶域が行う。ここは、解釈の済んだ
//! 道筋 ([`HostPath`]) で同じファイルを見分ける。

use std::collections::BTreeMap;

use crate::host::{FileToken, HostPath, Storage};

/// 開いているファイルの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileKey(u32);

/// 同じファイルを他が開くときに許すアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    /// 読み出しを許す。
    pub read: bool,
    /// 書き込みを許す。
    pub write: bool,
}

/// 開いているファイル。
#[derive(Debug)]
pub struct OpenFile {
    token: FileToken,
    path: HostPath,
    read: bool,
    write: bool,
    share: Share,
    position: u64,
    /// ゲストがまだ閉じていないか。
    held: bool,
    /// 終端していない要求の数。
    in_flight: u32,
}

impl OpenFile {
    /// ホストでの識別。
    #[must_use]
    pub const fn token(&self) -> FileToken {
        self.token
    }

    /// 読めるか。
    #[must_use]
    pub const fn readable(&self) -> bool {
        self.read
    }

    /// 書けるか。
    #[must_use]
    pub const fn writable(&self) -> bool {
        self.write
    }

    /// 次に読み書きする位置。
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// 終端していない要求があるか。
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.in_flight > 0
    }

    /// 転送したバイト数だけ位置を進める。
    pub const fn advance(&mut self, by: u64) {
        self.position = self.position.saturating_add(by);
    }
}

/// 開いているファイルの表。
#[derive(Debug, Default)]
pub struct Files {
    open: BTreeMap<FileKey, OpenFile>,
    next: u32,
}

impl Files {
    /// `path` を `read`・`write`・`share` で開くと、既に開いているものと共有の条件が衝突するか。
    #[must_use]
    pub fn conflicts(&self, path: &HostPath, read: bool, write: bool, share: Share) -> bool {
        self.open.values().filter(|file| file.held && file.path == *path).any(|file| {
            (read && !file.share.read) || (write && !file.share.write) || (file.read && !share.read) || (file.write && !share.write)
        })
    }

    /// 開いたファイルを登録する。
    pub fn insert(&mut self, token: FileToken, path: HostPath, read: bool, write: bool, share: Share) -> FileKey {
        let key = FileKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.open.insert(key, OpenFile { token, path, read, write, share, position: 0, held: true, in_flight: 0 });
        key
    }

    /// ゲストがまだ閉じていないファイル。
    #[must_use]
    pub fn get(&self, key: FileKey) -> Option<&OpenFile> {
        self.open.get(&key).filter(|file| file.held)
    }

    /// 未完了の要求を一つ数える。
    pub fn begin(&mut self, key: FileKey) {
        if let Some(file) = self.open.get_mut(&key) {
            file.in_flight = file.in_flight.saturating_add(1);
        }
    }

    /// 要求が終端した。`advance` だけ位置を進め、閉じられていて他に要求が無ければホストでも閉じる。
    pub fn end(&mut self, key: FileKey, advance: u64, storage: &mut dyn Storage) {
        let Some(file) = self.open.get_mut(&key) else { return };
        file.in_flight = file.in_flight.saturating_sub(1);
        file.advance(advance);
        self.sweep(key, storage);
    }

    /// ゲストがファイルを閉じた。未完了の要求が終わるまで、ホストのファイルは開いたままにする。
    pub fn close(&mut self, key: FileKey, storage: &mut dyn Storage) {
        if let Some(file) = self.open.get_mut(&key) {
            file.held = false;
        }
        self.sweep(key, storage);
    }

    /// 全てのファイルを、未完了の要求があっても閉じる (プロセスの終了)。
    pub fn close_all(&mut self, storage: &mut dyn Storage) {
        for file in std::mem::take(&mut self.open).into_values() {
            storage.close(file.token);
        }
    }

    /// 表に残っている数 (閉じられたが未完了の要求を持つものを含む)。
    #[must_use]
    pub fn len(&self) -> usize {
        self.open.len()
    }

    /// 表が空か。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    fn sweep(&mut self, key: FileKey, storage: &mut dyn Storage) {
        if self.open.get(&key).is_some_and(|file| !file.held && file.in_flight == 0)
            && let Some(file) = self.open.remove(&key)
        {
            storage.close(file.token);
        }
    }
}
