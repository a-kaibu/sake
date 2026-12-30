//! OS の名前と、ファイルの素性。

use super::*;

/// 記憶域の名前 (WTF-8) の OS の名前。バイトの名前の OS (Unix) は WTF-8 のバイトそのまま、Windows は UTF-16 の
/// 単位の並び (対になっていないサロゲートも損なわない)。
///
/// # 契約
/// - 後: [`wtf8_name`] で同じ名前に戻る OS の名前 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(unix)]
pub(super) fn os_name(name: &Wtf8) -> OsString {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::OsStr::from_bytes(name.as_bytes()).to_owned()
}

/// 記憶域の名前 (WTF-8) の OS の名前 (Windows は UTF-16 の単位の並び)。
///
/// # 契約
/// - 後: [`wtf8_name`] で同じ名前に戻る OS の名前 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(windows)]
pub(super) fn os_name(name: &Wtf8) -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&name.to_units())
}

/// OS の名前の記憶域の名前 (WTF-8)。
///
/// # 契約
/// - 拒む: WTF-8 でないバイトの名前 (Unix) は `None`
/// - 後: [`os_name`] の逆 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(unix)]
pub(super) fn wtf8_name(name: &std::ffi::OsStr) -> Option<Wtf8> {
    use std::os::unix::ffi::OsStrExt;
    Wtf8::from_bytes(name.as_bytes().to_vec())
}

/// OS の名前の記憶域の名前 (WTF-8)。Windows の名前はどの単位の並びも名前になる。
///
/// # 契約
/// - 拒む: なし (いつも `Some`)
/// - 後: [`os_name`] の逆 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(windows)]
pub(super) fn wtf8_name(name: &std::ffi::OsStr) -> Option<Wtf8> {
    use std::os::windows::ffi::OsStrExt;
    Some(Wtf8::from_units(&name.encode_wide().collect::<Vec<u16>>()))
}

/// ファイル `path` の番号と名前の数 (u32 を超える数は u32 の上限)。
#[cfg(unix)]
pub(super) fn identity(path: &Path) -> io::Result<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path)?;
    Ok(FileIdentity { node: metadata.ino(), links: u32::clamped(metadata.nlink()) })
}

/// ファイル `path` の番号と名前の数。
#[cfg(windows)]
pub(super) fn identity(path: &Path) -> io::Result<FileIdentity> {
    let handle = winapi_util::Handle::from_path_any(path)?;
    let information = winapi_util::file::information(&handle)?;
    Ok(FileIdentity { node: information.file_index(), links: u32::clamped(information.number_of_links()) })
}

/// 開いたファイル `file` を指す名前の数。
#[cfg(unix)]
pub(super) fn links_of(file: &fs::File) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink())
}

/// 開いたファイル `file` を指す名前の数。
#[cfg(windows)]
pub(super) fn links_of(file: &fs::File) -> io::Result<u64> {
    Ok(winapi_util::file::information(file)?.number_of_links())
}

/// `dir` の中で、大文字と小文字の違いを除いて `name` に一致する名前を探す。
pub(super) fn find(dir: &Path, name: &Wtf8) -> Result<Option<PathBuf>, StorageError> {
    let exact = dir.join(os_name(name));
    if exact.symlink_metadata().is_ok() {
        return Ok(Some(exact));
    }
    let entries = fs::read_dir(dir).map_err(|error| storage_error(&error))?;
    let wanted = fold_name(name);
    for entry in entries {
        let entry = entry.map_err(|error| storage_error(&error))?;
        if wtf8_name(&entry.file_name()).is_some_and(|found| fold_name(&found) == wanted) {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}
