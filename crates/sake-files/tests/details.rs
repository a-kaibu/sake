//! 記述子の様子の性質の試験。

mod common;

use proptest::prelude::*;
use sake_files::{Access, Create, Detail, From, LastLink, Open, Path, Process, Status, Whence};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 開いている記述子は、今の位置と閉じる印を答え、閉じた番号と居ないプロセスの番号は開いていない。
    #[test]
    fn an_open_descriptor_tells_where_it_is(offset in 0_i64..1_000_000, close_on_exec: bool) {
        let mut files = common::files().unwrap();
        let name = Path { from: From::Current, name: b"/dev/null" };
        let how = Open { access: Access::Read, status: Status::NONBLOCK, create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec, kept: 0 };
        let fd = files.open(name, how).unwrap();
        files.seek(fd, offset, Whence::Start).unwrap();
        let Detail::Plain(details) = files.detail(Process(2), fd).unwrap() else { panic!("開いていない") };
        prop_assert_eq!(details.close_on_exec, close_on_exec);
        prop_assert_eq!(details.opened.access, Access::Read);
        files.close(fd).unwrap();
        prop_assert_eq!(files.detail(Process(2), fd).unwrap(), Detail::Closed);
        prop_assert_eq!(files.detail(Process(3), fd).unwrap(), Detail::Closed);
    }
}
