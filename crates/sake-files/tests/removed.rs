//! 消されたディレクトリへは、名前を移せない。

use sake_files::store::InMemory;
use sake_files::{Access, Create, Files, Identity, LastLink, Open, Path, Process, Refusal, Replace, Rules, Start, Status, Time};

#[test]
fn nothing_is_renamed_into_a_removed_directory() {
    let identity = Identity { user: 1000, group: 1000 };
    let start = Start { process: Process(2), identity, root: identity, mode: 0o755, mask: 0o022, descriptors: 64, now: Time { seconds: 5, nanos: 0 } };
    for rules in [Rules::LINUX, Rules::MACOS] {
        let mut files = Files::new(rules, start, InMemory::new(1 << 20));
        let how = Open { access: Access::Write, status: Status::NONE, create: Create::Missing(0o600), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
        assert_eq!(files.make_directory(Path::here(b"/a"), 0o755), Ok(()));
        assert_eq!(files.enter(Path::here(b"/a")), Ok(()));
        assert_eq!(files.remove_directory(Path::here(b"/a")), Ok(()));
        assert!(files.open(Path::here(b"/file"), how).is_ok());
        assert_eq!(files.rename(Path::here(b"/file"), Path::here(b"inside"), Replace::Over), Err(Refusal::NoEntry.into()));
        assert_eq!(files.audit(), Ok(()));
    }
}
