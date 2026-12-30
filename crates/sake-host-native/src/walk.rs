//! 名前から、記憶域の場所を探す。

use super::*;

impl NativeHost {
    /// 道筋を在る所までたどり、残りの名前をつなぐ。
    ///
    /// # 契約
    /// - 拒む: 名前の無い道筋は `IsDirectory`、途中にファイルがあれば `PathNotFound`、読めなければその失敗
    /// - 後: 在る所まで大文字と小文字を区別せずにたどった道筋に、無い名前をつないだものと、無かった名前の数 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    pub(super) fn walk(&self, path: &HostPath) -> Result<(PathBuf, usize), StorageError> {
        let count = path.parts().len();
        if count == 0 {
            return Err(StorageError::IsDirectory);
        }
        let mut dir = self.root.clone();
        for (at, part) in path.parts().iter().enumerate() {
            if at > 0 && !dir.is_dir() {
                return Err(StorageError::PathNotFound);
            }
            let Some(found) = find(&dir, part)? else {
                let missing = path.parts().get(at..).unwrap_or_default();
                dir.extend(missing.iter().map(os_name));
                return Ok((dir, missing.len()));
            };
            dir = found;
        }
        Ok((dir, 0))
    }

    /// 二つの名前を扱う操作の片方の道筋。道筋が根なら `AccessDenied`。
    pub(super) fn named(&self, path: &HostPath) -> Result<(PathBuf, bool), StorageError> {
        match self.resolve(path) {
            Err(StorageError::IsDirectory) => Err(StorageError::AccessDenied),
            other => other,
        }
    }

    /// 二つの名前を扱う操作の、在るはずの元の場所。無ければ `NotFound`。
    pub(super) fn present(&self, path: &HostPath) -> Result<PathBuf, StorageError> {
        match self.named(path)? {
            (source, true) => Ok(source),
            (_, false) => Err(StorageError::NotFound),
        }
    }

    /// 道筋をたどる。最後の名前が無ければ、置かれるはずの場所と `false` を返す。
    pub(super) fn resolve(&self, path: &HostPath) -> Result<(PathBuf, bool), StorageError> {
        let (target, missing) = self.walk(path)?;
        if missing > 1 { Err(StorageError::PathNotFound) } else { Ok((target, missing == 0)) }
    }
}
