//! 偽のホストの記憶域の名前空間 (開く・閉じる・作る・消す・並べる)。読み書きの転送は lib.rs の `Transfers`。

use super::*;

impl Namespace for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 拒む: 根かディレクトリは IsDirectory。無いファイルで、親がディレクトリでなければ PathNotFound、作らない指定なら NotFound。あるファイルを新しく作る指定なら AlreadyExists @test(the_fake_host_follows_the_model)
    /// - 後: 無ければ空のファイルを作り、切り詰める指定なら空にして、開くたびに違う識別で開き、在ったかと長さを返す @test(the_fake_host_follows_the_model)
    /// - 変える: self.files, self.spelled, self.next_token, self.open
    /// - 失敗: 何も変えない @test(the_fake_host_follows_the_model)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let original = path;
        let path = path.folded();
        if path.parts().is_empty() || self.is_directory(&path) {
            return Err(StorageError::IsDirectory);
        }
        let existed = self.files.contains_key(&path);
        if !existed {
            let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
            if !parent.parts().is_empty() && !self.is_directory(&parent) {
                return Err(StorageError::PathNotFound);
            }
            match how.create {
                Create::Never => return Err(StorageError::NotFound),
                Create::IfMissing | Create::New => {
                    self.files.insert(path.clone(), Vec::new());
                    self.spell(original);
                }
            }
        } else if how.create == Create::New {
            return Err(StorageError::AlreadyExists);
        }
        if how.truncate
            && let Some(contents) = self.files.get_mut(&path)
        {
            contents.clear();
        }
        let len = self.files.get(&path).map_or(0, |contents| u64::try_from(contents.len()).unwrap_or(u64::MAX));
        let file = FileToken(self.next_token);
        self.next_token = self.next_token.saturating_add(1);
        self.open.insert(file, path);
        Ok(Opened { file, existed, len })
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 名前の無い道筋は AccessDenied、親がディレクトリでなければ PathNotFound。作るものが既にあれば AlreadyExists。消すものが無ければ NotFound、ファイルを消す先がディレクトリなら IsDirectory、ディレクトリを消す先がファイルなら NotDirectory、空でなければ NotEmpty @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 後: ディレクトリを作るか、ファイルか空のディレクトリを消す。ファイルを消したら、その上のディレクトリは残す @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 変える: self.files, self.directories, self.spelled
    /// - 失敗: 何も変えない @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let original = path;
        let path = path.folded();
        let Some((_, parent)) = path.parts().split_last() else { return Err(StorageError::AccessDenied) };
        let parent = HostPath::new(parent.to_vec());
        if !self.is_directory(&parent) {
            return Err(StorageError::PathNotFound);
        }
        let (file, directory) = (self.files.contains_key(&path), self.is_directory(&path));
        match change {
            Change::CreateDirectory if file || directory => Err(StorageError::AlreadyExists),
            Change::CreateDirectory => {
                self.directories.insert(path);
                self.spell(original);
                Ok(())
            }
            Change::RemoveFile if directory => Err(StorageError::IsDirectory),
            Change::RemoveFile if !file => Err(StorageError::NotFound),
            Change::RemoveFile => {
                self.files.remove(&path);
                self.spelled.remove(&path);
                if !parent.parts().is_empty() {
                    self.directories.insert(parent);
                }
                Ok(())
            }
            Change::RemoveDirectory if file => Err(StorageError::NotDirectory),
            Change::RemoveDirectory if !directory => Err(StorageError::NotFound),
            Change::RemoveDirectory if self.has_children(&path) => Err(StorageError::NotEmpty),
            Change::RemoveDirectory => {
                self.directories.remove(&path);
                self.spelled.remove(&path);
                Ok(())
            }
        }
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: ファイルなら `NotDirectory`、無いディレクトリは親がディレクトリなら `NotFound`、でなければ `PathNotFound`
    /// - 後: すぐ下のファイル (長さも) とディレクトリ (作ったものと、より下のものの途中にあるもの) の、置いたときの綴りの名前の順 @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let path = path.folded();
        if self.files.contains_key(&path) {
            return Err(StorageError::NotDirectory);
        }
        if !self.is_directory(&path) {
            let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
            return Err(if self.is_directory(&parent) { StorageError::NotFound } else { StorageError::PathNotFound });
        }
        let depth = path.parts().len();
        let mut children: BTreeMap<HostPath, ListedKind> = BTreeMap::new();
        let below = |other: &HostPath| other.parts().len() > depth && other.parts().starts_with(path.parts());
        for (file, contents) in &self.files {
            if below(file) {
                let child = HostPath::new(file.parts().get(..depth.saturating_add(1)).unwrap_or_default().to_vec());
                let kind = if file.parts().len() == depth.saturating_add(1) { ListedKind::File { len: len64(contents.len()) } } else { ListedKind::Directory };
                children.insert(child, kind);
            }
        }
        for directory in &self.directories {
            if below(directory) {
                children.insert(HostPath::new(directory.parts().get(..depth.saturating_add(1)).unwrap_or_default().to_vec()), ListedKind::Directory);
            }
        }
        let mut listed = Vec::with_capacity(children.len());
        for (child, kind) in children {
            let folded = child.parts().last().cloned().unwrap_or_default();
            let name = self.spelled.get(&child).cloned().unwrap_or(folded);
            listed.push(Listed { name, kind });
        }
        listed.sort();
        Ok(listed)
    }

    /// # 契約
    /// - 前: なし
    /// - 後: そのファイルを閉じる (知らない識別なら何もしない) @test(the_fake_host_follows_the_model)
    /// - 変える: self.open
    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }
}
