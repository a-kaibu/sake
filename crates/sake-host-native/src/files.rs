//! ファイルの名前空間。

use super::*;

impl Namespace for NativeHost {
    /// # 契約
    /// - 拒む: 道筋をたどれない、ディレクトリ、作らない指定で無い、新しく作る指定で既にある、ホストが開けなければ `StorageError` @test(opening_follows_the_create_rules)
    /// - 後: 求めた開き方で開き (無ければ作り、求めれば切り詰め)、新しい識別と前からあったかと長さを返す @test(opening_follows_the_create_rules)
    /// - 失敗: 変えうる 外のファイル — 作るか切り詰めた後で長さを読めずに止まる @test(opening_follows_the_create_rules)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let (target, existed) = self.resolve(path)?;
        if existed && target.is_dir() {
            return Err(StorageError::IsDirectory);
        }
        match (existed, how.create) {
            (false, Create::Never) => return Err(StorageError::NotFound),
            (true, Create::New) => return Err(StorageError::AlreadyExists),
            (false, Create::IfMissing | Create::New) | (true, Create::Never | Create::IfMissing) => {}
        }
        let mut options = OpenOptions::new();
        // 書き込みを求めていなくても、作る・切り詰めるには書き込みで開く必要がある。
        let alters = how.truncate || !existed;
        options.read(how.read || !how.write).write(how.write || alters).create(!existed).truncate(how.truncate);
        let file = options.open(&target).map_err(|error| storage_error(&error))?;
        let len = file.metadata().map_err(|error| storage_error(&error))?.len();
        let linked = links_of(&file).map_err(|error| storage_error(&error))? > 1;
        let token = FileToken(self.next_token);
        self.next_token = self.next_token.saturating_add(1);
        self.open.insert(token, disk::Disk::new(file));
        Ok(Opened { file: token, existed, len, linked })
    }

    /// # 契約
    /// - 拒む: 道筋をたどれなければその失敗。作るものが既にあれば `AlreadyExists`、消すものが無ければ `NotFound`、ファイルを消す先がディレクトリなら `IsDirectory`、ディレクトリを消す先がファイルなら `NotDirectory`、空でないディレクトリは `NotEmpty`、ホストの失敗はその失敗 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 後: ディレクトリを (`CreateTree` なら上の無いディレクトリごと) 作るか、ファイルか空のディレクトリを消した @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる 外のファイル — 失敗は OS の一度の操作 (create_dir・create_dir_all・remove_file・remove_dir) が返すもので、その操作の後に sake の失敗の経路は無い。OS の操作が失敗したときに何を残すかは OS の約束に依る @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let found = if change == Change::CreateTree { self.walk(path).map(|(target, missing)| (target, missing == 0)) } else { self.resolve(path) };
        let (target, existed) = match found {
            Err(StorageError::IsDirectory) => return Err(StorageError::AccessDenied),
            other => other?,
        };
        let result = match (change, existed) {
            (Change::CreateDirectory | Change::CreateTree, true) => return Err(StorageError::AlreadyExists),
            (Change::RemoveDirectory | Change::RemoveFile, false) => return Err(StorageError::NotFound),
            (Change::CreateDirectory, false) => fs::create_dir(&target),
            (Change::CreateTree, false) => fs::create_dir_all(&target),
            (Change::RemoveFile, true) if target.is_dir() => return Err(StorageError::IsDirectory),
            (Change::RemoveFile, true) => fs::remove_file(&target),
            (Change::RemoveDirectory, true) if !target.is_dir() => return Err(StorageError::NotDirectory),
            (Change::RemoveDirectory, true) => fs::remove_dir(&target),
        };
        result.map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 拒む: [`Namespace::relocate`] の順と失敗。ホストの失敗はその失敗 @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 後: 移すなら OS の名前の付け替え (同じ道筋なら最後の名前の綴りを `to` のものに、在るファイルを置き換えるなら置き換えて)、写すなら OS の写し (在る先は同じファイルのまま中身を置き換える)。`to` のファイルの長さ (ディレクトリは 0) を返す @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる 外のファイル — 失敗は OS の一度の操作 (rename・copy) か、その後の長さの読み出しが返すもの @test(relocations_agree_between_the_native_and_fake_hosts)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        if from.parts().is_empty() || to.parts().is_empty() {
            return Err(StorageError::AccessDenied);
        }
        let source = self.present(from)?;
        let directory = source.is_dir();
        if directory && how.how != Relocate::Move {
            return Err(StorageError::IsDirectory);
        }
        let (target, exists) = self.named(to)?;
        let length = |path: &std::path::Path| -> Result<u64, StorageError> {
            let metadata = fs::metadata(path).map_err(|error| storage_error(&error))?;
            Ok(if metadata.is_dir() { 0 } else { metadata.len() })
        };
        let (folded_from, folded_to) = (from.folded(), to.folded());
        if folded_from == folded_to {
            return match how.how {
                Relocate::Move => {
                    let respelled = match (source.parent(), to.parts().last()) {
                        (Some(dir), Some(last)) => dir.join(os_name(last)),
                        (None, _) | (_, None) => source.clone(),
                    };
                    fs::rename(&source, &respelled).map_err(|error| storage_error(&error))?;
                    length(&respelled)
                }
                Relocate::Copy | Relocate::Reserve if how.replace => length(&source),
                Relocate::Copy | Relocate::Reserve => Err(StorageError::AlreadyExists),
            };
        }
        // 同じ中身の違う名前 (ハードリンク): 移すと元の名前だけが消え、写すのは同じ名前へ写すのと同じ (guest/hardlink.golden)。
        // OS の rename は何もせず、copy は中身を切り詰めるので、ここで扱う。
        if exists && !directory && !target.is_dir() {
            let node = |path: &std::path::Path| identity(path).map(|found| found.node).map_err(|error| storage_error(&error));
            if node(&source)? == node(&target)? {
                return match how.how {
                    Relocate::Move => {
                        fs::remove_file(&source).map_err(|error| storage_error(&error))?;
                        length(&target)
                    }
                    Relocate::Copy | Relocate::Reserve if how.replace => length(&source),
                    Relocate::Copy | Relocate::Reserve => Err(StorageError::AlreadyExists),
                };
            }
        }
        if directory && folded_to.parts().starts_with(folded_from.parts()) {
            return Err(StorageError::AccessDenied);
        }
        if exists && target.is_dir() {
            return Err(if how.replace || how.how != Relocate::Move { StorageError::IsDirectory } else { StorageError::AlreadyExists });
        }
        if exists && !how.replace {
            return Err(StorageError::AlreadyExists);
        }
        match how.how {
            Relocate::Move => {
                // ディレクトリでファイルを置き換える (Windows の MoveFileExA の REPLACE_EXISTING、guest/movecopy.golden の
                // ex.dir_onto_file_replace)。OS の rename はディレクトリでファイルを置き換えないので、先に消す。
                if directory && exists {
                    fs::remove_file(&target).map_err(|error| storage_error(&error))?;
                }
                fs::rename(&source, &target).map_err(|error| storage_error(&error))?;
            }
            Relocate::Copy => {
                fs::copy(&source, &target).map_err(|error| storage_error(&error))?;
            }
            Relocate::Reserve => {
                let len = length(&source)?;
                // 在る写し先は同じファイルのまま (開いている識別を保つ) 長さだけを作り直す。
                let file = fs::File::create(&target).map_err(|error| storage_error(&error))?;
                file.set_len(len).map_err(|error| storage_error(&error))?;
            }
        }
        length(&target)
    }

    /// # 契約
    /// - 拒む: [`Namespace::link`] の順と失敗。ホストの失敗はその失敗 @test(links_agree_between_the_native_and_fake_hosts)
    /// - 後: OS のハードリンクを足す @test(links_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる 外のファイル — 失敗は OS の一度の操作 (hard_link) が返すもの @test(links_agree_between_the_native_and_fake_hosts)
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        if existing.parts().is_empty() || name.parts().is_empty() {
            return Err(StorageError::AccessDenied);
        }
        let source = self.present(existing)?;
        if source.is_dir() {
            return Err(StorageError::IsDirectory);
        }
        let (target, exists) = self.named(name)?;
        if exists {
            return Err(StorageError::AlreadyExists);
        }
        fs::hard_link(&source, &target).map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 拒む: 道筋をたどれなければその失敗、最後の名前が無ければ `NotFound` @test(links_agree_between_the_native_and_fake_hosts)
    /// - 後: ファイルは OS の番号と名前の数、ディレクトリは `None` @test(links_agree_between_the_native_and_fake_hosts)
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        if path.parts().is_empty() {
            return Ok(None);
        }
        let (target, found) = self.resolve(path)?;
        if !found {
            return Err(StorageError::NotFound);
        }
        if target.is_dir() {
            return Ok(None);
        }
        identity(&target).map(Some).map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 拒む: 道筋をたどれなければその失敗 (最後の名前が無ければ `NotFound`)、ファイルなら `NotDirectory`、WTF-8 でない名前と読めなければ `Failed` かその失敗
    /// - 後: ディレクトリの中の各々の名前と種類 (ファイルは長さも)、名前の順 @test(listings_agree_between_the_native_and_fake_hosts)
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let dir = if path.parts().is_empty() {
            self.root.clone()
        } else {
            match self.resolve(path)? {
                (_, false) => return Err(StorageError::NotFound),
                (dir, true) if !dir.is_dir() => return Err(StorageError::NotDirectory),
                (dir, true) => dir,
            }
        };
        let mut listed = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|error| storage_error(&error))? {
            let entry = entry.map_err(|error| storage_error(&error))?;
            let name = wtf8_name(&entry.file_name()).ok_or(StorageError::Failed)?;
            let metadata = entry.metadata().map_err(|error| storage_error(&error))?;
            let kind = if metadata.is_dir() { ListedKind::Directory } else { ListedKind::File { len: metadata.len() } };
            listed.push(Listed { name, kind });
        }
        listed.sort();
        Ok(listed)
    }

    /// # 契約
    /// - 後: 開いたファイルを閉じる。無い識別なら何もしない @test(the_command_records_replays_and_minimizes_a_native_run)
    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }
}
