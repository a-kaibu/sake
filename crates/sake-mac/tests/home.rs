//! 始めのファイルの層。

use sake_files::Path;
use sake_mac::home::files;

#[test]
fn the_working_directory_is_empty_and_devices_exist() {
    let mut files = files().unwrap();
    assert!(files.stat(Path::here(b"/dev/null"), true).is_ok());
    // (作業ディレクトリには何も無いので、装置の名前は相対の道では見えない)
    assert!(files.stat(Path::here(b"dev"), true).is_err());
    assert!(files.stat(Path::here(b"/Users/sake"), true).is_ok());
}
