//! 偽のホストの記憶域の名前空間 (開く・閉じる・作る・消す・並べる)。読み書きの転送は lib.rs の `Transfers`。

use std::sync::Arc;
use sake_num::Clamped;
use super::*;

impl FakeHost {
    /// 二つの名前を扱う操作の、二つの道筋の直ぐ上のディレクトリ。
    ///
    /// # 契約
    /// - 拒む: どちらかが根なら `AccessDenied`、`left` の上がディレクトリでなければ `PathNotFound`
    /// - 後: 各々の終わりの名前を除いた道筋 @test(links_agree_between_the_native_and_fake_hosts)
    fn parents(&self, (left, right): (&HostPath, &HostPath)) -> Result<(HostPath, HostPath), StorageError> {
        let (Some((_, left)), Some((_, right))) = (left.parts().split_last(), right.parts().split_last()) else { return Err(StorageError::AccessDenied) };
        let (left, right) = (HostPath::new(left.to_vec()), HostPath::new(right.to_vec()));
        if !self.is_directory(&left) {
            return Err(StorageError::PathNotFound);
        }
        Ok((left, right))
    }
}

impl Namespace for FakeHost {
    /// # 契約
    /// - 拒む: 根かディレクトリは IsDirectory。無いファイルで、親がディレクトリでなければ PathNotFound、作らない指定なら NotFound。あるファイルを新しく作る指定なら AlreadyExists @test(the_fake_host_follows_the_model)
    /// - 後: 無ければ空のファイルを作り、切り詰める指定なら空にして、開くたびに違う識別で開き、在ったかと長さを返す @test(the_fake_host_follows_the_model)
    /// - 変える: self.files, self.spelled, self.next_token, self.open
    /// - 失敗: 何も変えない @test(the_fake_host_follows_the_model)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        self.scripted(Call::Open)?;
        let original = path;
        let path = path.folded().into_path();
        if path.parts().is_empty() || self.is_directory(&path) {
            return Err(StorageError::IsDirectory);
        }
        let existed = self.files.contains(&path);
        if !existed {
            let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
            if !parent.parts().is_empty() && !self.is_directory(&parent) {
                return Err(StorageError::PathNotFound);
            }
            match how.create {
                Create::Never => return Err(StorageError::NotFound),
                Create::IfMissing | Create::New => {
                    self.files.put(path.clone(), Vec::new());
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
        let len = self.files.get(&path).map_or(0, |contents| u64::clamped(contents.len()));
        let linked = self.files.named_twice(&path);
        let file = FileToken(self.next_token);
        self.next_token = self.next_token.saturating_add(1);
        self.open.insert(file, Arc::new(path));
        Ok(Opened { file, existed, len, linked })
    }

    /// # 契約
    /// - 拒む: 名前の無い道筋は AccessDenied、親がディレクトリでなければ (`CreateTree` は途中にファイルがあれば) PathNotFound。作るものが既にあれば AlreadyExists。消すものが無ければ NotFound、ファイルを消す先がディレクトリなら IsDirectory、ディレクトリを消す先がファイルなら NotDirectory、空でなければ NotEmpty @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 後: ディレクトリを (`CreateTree` なら上の無いディレクトリごと) 作るか、ファイルか空のディレクトリを消す。ファイルを消したら、その上のディレクトリは残す @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 変える: self.files, self.directories, self.spelled
    /// - 失敗: 何も変えない @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        self.scripted(Call::Change)?;
        let original = path;
        let path = path.folded().into_path();
        let Some((_, parent)) = path.parts().split_last() else { return Err(StorageError::AccessDenied) };
        let parent = HostPath::new(parent.to_vec());
        let reachable = if change == Change::CreateTree { !self.passes_file(&parent) } else { self.is_directory(&parent) };
        if !reachable {
            return Err(StorageError::PathNotFound);
        }
        let (file, directory) = (self.files.contains(&path), self.is_directory(&path));
        match change {
            Change::CreateDirectory | Change::CreateTree if file || directory => Err(StorageError::AlreadyExists),
            Change::CreateTree => {
                let mut above = Vec::new();
                for part in path.parts() {
                    above.push(part.clone());
                    self.directories.insert(HostPath::new(above.clone()));
                }
                self.spell(original);
                Ok(())
            }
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
    /// - 拒む: [`Namespace::relocate`] の順と失敗 @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 後: 移すなら `from` とその下のもの (内容・ディレクトリ・綴り・開いている識別) を `to` の下へ付け替え、`from` の親のディレクトリは残し、置き換えた先のファイルの開いている識別は閉じたものとし、その名前の綴りは残す。写すなら `to` の内容を `from` の内容にする (在れば綴りはそのまま)。`to` のファイルの長さを返す @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 変える: self.files, self.directories, self.spelled, self.open
    /// - 失敗: 何も変えない @test(relocations_agree_between_the_native_and_fake_hosts)
    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        self.scripted(Call::Relocate)?;
        let (spelled_to, from, to) = (to, from.folded().into_path(), to.folded().into_path());
        let (from_parent, to_parent) = self.parents((&from, &to))?;
        let directory = self.is_directory(&from);
        if !directory && !self.files.contains(&from) {
            return Err(StorageError::NotFound);
        }
        if directory && how.how != Relocate::Move {
            return Err(StorageError::IsDirectory);
        }
        if !self.is_directory(&to_parent) {
            return Err(StorageError::PathNotFound);
        }
        let (to_file, to_directory) = (self.files.contains(&to), self.is_directory(&to));
        if from == to && how.how != Relocate::Move && !how.replace {
            return Err(StorageError::AlreadyExists);
        }
        if from == to {
            if how.how == Relocate::Move
                && let Some(name) = spelled_to.parts().last()
            {
                self.spelled.insert(to.clone(), name.clone());
            }
            return Ok(self.length(&to));
        }
        if directory && to.parts().starts_with(from.parts()) {
            return Err(StorageError::AccessDenied);
        }
        if to_directory {
            return Err(if how.replace || how.how != Relocate::Move { StorageError::IsDirectory } else { StorageError::AlreadyExists });
        }
        // 同じ中身の違う名前 (ハードリンク): 移すと元の名前だけが消え、写すのは同じ名前へ写すのと同じ (guest/hardlink.golden)。
        if to_file && !directory && self.files.same(&from, &to) {
            return match how.how {
                Relocate::Move => {
                    self.files.remove(&from);
                    self.spelled.remove(&from);
                    self.open.retain(|_, path| **path != from);
                    if !from_parent.parts().is_empty() {
                        self.directories.insert(from_parent);
                    }
                    Ok(self.length(&to))
                }
                Relocate::Copy | Relocate::Reserve if how.replace => Ok(self.length(&to)),
                Relocate::Copy | Relocate::Reserve => Err(StorageError::AlreadyExists),
            };
        }
        if to_file && !how.replace {
            return Err(StorageError::AlreadyExists);
        }
        match how.how {
            Relocate::Copy | Relocate::Reserve => {
                let mut contents = self.files.get(&from).cloned().unwrap_or_default();
                if how.how == Relocate::Reserve {
                    contents.fill(0);
                }
                let len = len64(contents.len());
                self.files.put(to, contents);
                self.spell(spelled_to);
                Ok(len)
            }
            Relocate::Move => {
                self.files.remove(&to);
                self.open.retain(|_, path| **path != to);
                // 置き換えたファイルの名前は、在った綴りのまま (実ホストは在る名前へ付け替える)。
                let kept = self.spelled.remove(&to);
                self.files.rename(|path| rebased(path, &from, &to));
                self.directories = std::mem::take(&mut self.directories).into_iter().map(|path| rebased(path, &from, &to)).collect();
                self.spelled = std::mem::take(&mut self.spelled).into_iter().map(|(path, name)| (rebased(path, &from, &to), name)).collect();
                for path in self.open.values_mut() {
                    *path = Arc::new(rebased(HostPath::clone(path), &from, &to));
                }
                if let Some(name) = kept.or_else(|| spelled_to.parts().last().cloned()) {
                    self.spelled.insert(to.clone(), name);
                }
                self.spell(spelled_to);
                if !from_parent.parts().is_empty() {
                    self.directories.insert(from_parent);
                }
                Ok(self.length(&to))
            }
        }
    }

    /// # 契約
    /// - 拒む: [`Namespace::link`] の順と失敗 @test(links_agree_between_the_native_and_fake_hosts)
    /// - 後: 同じ中身を指す名前を足し、置いた綴りを覚える @test(links_agree_between_the_native_and_fake_hosts)
    /// - 変える: self.files, self.spelled
    /// - 失敗: 何も変えない @test(links_agree_between_the_native_and_fake_hosts)
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        self.scripted(Call::Link)?;
        let (spelled, existing, name) = (name, existing.folded().into_path(), name.folded().into_path());
        let (_, to_parent) = self.parents((&existing, &name))?;
        if self.is_directory(&existing) {
            return Err(StorageError::IsDirectory);
        }
        if !self.files.contains(&existing) {
            return Err(StorageError::NotFound);
        }
        if !self.is_directory(&to_parent) {
            return Err(StorageError::PathNotFound);
        }
        if self.is_directory(&name) || !self.files.link(&existing, name) {
            return Err(StorageError::AlreadyExists);
        }
        self.spell(spelled);
        Ok(())
    }

    /// # 契約
    /// - 拒む: [`Namespace::identify`] の失敗 @test(links_agree_between_the_native_and_fake_hosts)
    /// - 後: ファイルは中身の番号と名前の数、ディレクトリは `None` @test(links_agree_between_the_native_and_fake_hosts)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        self.scripted(Call::Link)?;
        let path = path.folded().into_path();
        if let Some((node, links)) = self.files.identity(&path) {
            return Ok(Some(FileIdentity { node, links: u32::clamped(links) }));
        }
        if self.is_directory(&path) {
            return Ok(None);
        }
        let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
        Err(if self.is_directory(&parent) { StorageError::NotFound } else { StorageError::PathNotFound })
    }

    /// # 契約
    /// - 拒む: ファイルなら `NotDirectory`、無いディレクトリは親がディレクトリなら `NotFound`、でなければ `PathNotFound`
    /// - 後: すぐ下のファイル (長さも) とディレクトリ (作ったものと、より下のものの途中にあるもの) の、置いたときの綴りの名前の順 @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        self.scripted(Call::List)?;
        let path = path.folded().into_path();
        if self.files.contains(&path) {
            return Err(StorageError::NotDirectory);
        }
        if !self.is_directory(&path) {
            let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
            return Err(if self.is_directory(&parent) { StorageError::NotFound } else { StorageError::PathNotFound });
        }
        let depth = path.parts().len();
        let mut children: BTreeMap<HostPath, ListedKind> = BTreeMap::new();
        let below = |other: &HostPath| other.parts().len() > depth && other.parts().starts_with(path.parts());
        for (file, contents) in self.files.iter() {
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
    /// - 後: そのファイルを閉じる (知らない識別なら何もしない) @test(the_fake_host_follows_the_model)
    /// - 変える: self.open
    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }
}

/// `path` が `from` か、その下なら、同じ残りを `to` の下へ付けた道筋。他はそのまま。
///
/// # 契約
/// - 後: `path` が `from` で始まれば `to` に残りを足した道筋、でなければ `path` @test(relocations_agree_between_the_native_and_fake_hosts)
fn rebased(path: HostPath, from: &HostPath, to: &HostPath) -> HostPath {
    match path.parts().strip_prefix(from.parts()) {
        Some(rest) => HostPath::new(to.parts().iter().chain(rest).cloned().collect()),
        None => path,
    }
}
