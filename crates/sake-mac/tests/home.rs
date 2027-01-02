//! 始めのファイルの層。

use sake_files::{Hosted, Links, Path, Stamp};
use sake_mac::home::{files, put};

#[test]
fn the_working_directory_is_empty_and_devices_exist() {
    let mut files = files().unwrap();
    assert!(files.stat(Path::here(b"/dev/null"), Links::Follow).is_ok());
    // (作業ディレクトリには何も無いので、装置の名前は相対の道では見えない)
    assert!(files.stat(Path::here(b"dev"), Links::Follow).is_err());
    assert!(files.stat(Path::here(b"/Users/sake"), Links::Follow).is_ok());
}

#[test]
fn the_host_puts_files_the_user_owns() {
    let mut files = files().unwrap();
    put(&mut files, b"/Users/sake/data", Hosted::Folder(Stamp::Now)).unwrap();
    put(&mut files, b"/Users/sake/data/a", Hosted::Program(b"abc", Stamp::Now)).unwrap();
    // (在るディレクトリはそのまま使い、在るファイルは置き直さない)
    put(&mut files, b"/Users/sake/data", Hosted::Folder(Stamp::Now)).unwrap();
    assert!(put(&mut files, b"/Users/sake/data/a", Hosted::Program(b"x", Stamp::Now)).is_err());
    // 相対の道で見える、利用者 (501) のもの
    let shown = files.stat(Path::here(b"data/a"), Links::Follow).unwrap();
    assert_eq!((shown.owner.user, shown.size), (501, 3));
}
