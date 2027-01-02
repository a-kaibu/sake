//! 写したファイルの覚えは、付け替えと消すことを追う。

use sake_ordered::BTreeSet;

use proptest::prelude::*;
use sake_files::store::InMemory;
use sake_files::{Access, Change, Create, Files, Notice, LastLink, Open, Path, Replace, Status};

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

proptest! {
    #[test]
    fn a_mapped_file_is_closed_when_unmapped(mapped in any::<bool>(), unlinked in any::<bool>()) {
        let (mut files, fd) = with_file()?;
        files.keep_notices(true);
        let file = if mapped { files.keep_mapped_open(fd).map_err(failed)? } else { None };
        prop_assert_eq!(files.has_fresh_mappings(), mapped);
        prop_assert_eq!(files.close(fd), Ok(()));
        if unlinked {
            prop_assert_eq!(files.unlink(Path::here(b"/file")), Ok(()));
        }
        prop_assert_eq!(closes(&mut files), usize::from(!mapped));
        if let Some(file) = file {
            prop_assert_eq!(files.unmap_except(&BTreeSet::from([file])), Ok(()));
            prop_assert!(!files.has_fresh_mappings());
            prop_assert_eq!(closes(&mut files), 0);
            prop_assert_eq!(files.unmap_except(&BTreeSet::new()), Ok(()));
            prop_assert_eq!(closes(&mut files), 1);
            prop_assert!(files.mapped(file).is_err());
        }
    }

    #[test]
    fn an_executed_file_is_closed_when_unmapped(refused in any::<bool>()) {
        let (mut files, fd) = with_file()?;
        prop_assert_eq!(files.close(fd), Ok(()));
        prop_assert_eq!(files.set_mode(Path::here(b"/file"), 0o700), Ok(()));
        let program = files.executable(Path::here(b"/file"), LastLink::Follow).map_err(failed)?;
        files.keep_notices(true);
        if refused {
            prop_assert_eq!(files.probed(&program), Ok(()));
            prop_assert_eq!(closes(&mut files), 1);
        } else {
            let file = files.keep_mapped(&program).map_err(failed)?;
            prop_assert_eq!(closes(&mut files), 0);
            prop_assert_eq!(files.mapped(file).map_err(failed)?.name, b"/file".to_vec());
            prop_assert_eq!(files.unmap_except(&BTreeSet::new()), Ok(()));
            prop_assert_eq!(closes(&mut files), 1);
        }
    }
}

/// 閉じた知らせの数。
fn closes(files: &mut Files<InMemory>) -> usize {
    files.take_notices().iter().filter(|notice| matches!(notice, Notice::Object { change: Change::Closed { .. }, .. })).count()
}
