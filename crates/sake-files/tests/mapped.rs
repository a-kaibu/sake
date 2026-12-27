//! 写したファイルの覚えは、付け替えと消すことを追う。

use proptest::prelude::*;
use sake_files::store::InMemory;
use sake_files::{Access, Create, Files, LastLink, Open, Path, Replace, Status};

mod common;
use common::files;

/// `/file` を書けるように開いた表。
fn with_file() -> Result<(Files<InMemory>, i32), TestCaseError> {
    let mut files = files().map_err(failed)?;
    let how = Open { access: Access::Write, status: Status::NONBLOCK, create: Create::Missing(0o600), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
    let fd = files.open(Path::here(b"/file"), how).map_err(failed)?;
    Ok((files, fd))
}

fn failed(failure: sake_files::Failure) -> TestCaseError {
    TestCaseError::fail(format!("{failure:?}"))
}

proptest! {
    #[test]
    fn a_mapped_file_is_named_after_each_rename(names in prop::collection::vec("[a-z]{1,6}".prop_filter("/dev と /proc は、付け替え先にできないディレクトリとして表にある", |name| name != "dev" && name != "proc"), 1..6), unlinked in any::<bool>()) {
        let (mut files, fd) = with_file()?;
        let file = files.keep_mapped_open(fd).map_err(failed)?;
        let file = file.ok_or_else(|| TestCaseError::fail("no name"))?;
        prop_assert_eq!(files.keep_mapped_open(fd), Ok(Some(file)));
        let inode = files.mapped(file).map_err(failed)?.inode;
        let mut at = b"/file".to_vec();
        for name in names {
            let to = [b"/".as_slice(), name.as_bytes()].concat();
            prop_assert_eq!(files.rename(Path::here(&at), Path::here(&to), Replace::Over), Ok(()));
            at = to;
            let mapped = files.mapped(file).map_err(failed)?;
            prop_assert_eq!((mapped.name, mapped.inode), (at.clone(), inode));
        }
        prop_assert_eq!(files.close(fd), Ok(()));
        if unlinked {
            prop_assert_eq!(files.unlink(Path::here(&at)), Ok(()));
            at.extend_from_slice(b" (deleted)");
        }
        let mapped = files.mapped(file).map_err(failed)?;
        prop_assert_eq!((mapped.name, mapped.inode), (at, inode));
    }
}

