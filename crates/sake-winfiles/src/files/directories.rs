//! 開いたディレクトリ。

use sake_host::FoldedPath;

use crate::stamps::Wishes;

use super::{FileKey, Files, OpenDirectory, Opening};

impl Files {
    /// ゲストが閉じていないファイルの道筋。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じたか無い鍵なら `None`
    /// - 後: そのファイルの道筋 (大文字と小文字の違いを除いた形) @test(open_files_follow_the_model)
    #[must_use]
    pub fn path(&self, key: FileKey) -> Option<&FoldedPath> {
        self.get(key).map(|file| &file.path)
    }

    /// ディレクトリ `path` を `opening` で開いた。
    ///
    /// # 契約
    /// - 後: 新しい鍵で覚える @test(sake::guests dirhandle::the_default_host_matches_windows)
    pub fn open_directory(&mut self, path: FoldedPath, opening: Opening) -> FileKey {
        let key = FileKey::new(self.next);
        self.next = self.next.wrapping_add(1);
        self.directories.insert(key, OpenDirectory::new(path, opening));
        key
    }

    /// 開いているディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 無い鍵なら `None`
    /// - 後: その鍵のディレクトリ @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub fn directory(&self, key: FileKey) -> Option<&OpenDirectory> {
        self.directories.get(&key)
    }

    /// ディレクトリのハンドルを一つ写した (DuplicateHandle)。
    ///
    /// # 契約
    /// - 後: ハンドルの数を一つ増やす。無い鍵なら何もしない @test(sake::guests dirhandle::the_default_host_matches_windows)
    pub fn duplicated_directory(&mut self, key: FileKey) {
        if let Some(directory) = self.directories.get_mut(&key) {
            directory.handles = directory.handles.saturating_add(1);
        }
    }

    /// ディレクトリのハンドルを一つ閉じた。最後なら忘れる。
    ///
    /// # 契約
    /// - 後: ハンドルの数を一つ減らし、0 になれば表から消す。無い鍵なら何もしない @test(sake::guests dirhandle::the_default_host_matches_windows)
    pub fn close_directory(&mut self, key: FileKey) {
        if let Some(directory) = self.directories.get_mut(&key) {
            directory.handles = directory.handles.saturating_sub(1);
            if directory.handles == 0 {
                self.directories.remove(&key);
            }
        }
    }

    /// 開いたディレクトリの三つの時刻を、時刻 `now` に `wishes` で決めた (SetFileTime)。
    ///
    /// # 契約
    /// - 後: 表にあれば、その道筋の時刻を [`Stamps::set`] で決める @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, FileKey, Wishes, u64))]
    pub fn set_directory_times(&mut self, key: FileKey, wishes: Wishes, now: u64) {
        let Some(directory) = self.directories.get(&key) else { return };
        self.stamps.set(&directory.path, wishes, now);
    }

    /// 道筋 `path` のディレクトリを開いているか。
    ///
    /// # 契約
    /// - 後: 道筋が `path` のディレクトリがあれば真 @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub fn directory_held(&self, path: &FoldedPath) -> bool {
        self.directories.values().any(|directory| directory.path == *path)
    }
}
