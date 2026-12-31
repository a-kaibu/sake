use proptest::prelude::*;
use sake_tty_core::{End, Urgency};

use crate::path::{From, Path};
use crate::tests::files;
use crate::{Access, Create, Failure, Identity, LastLink, Open, Refusal, Status};

const fn read_write() -> Open {
    Open { access: Access::ReadWrite, status: Status::NONE, create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
}

const fn at(name: &[u8]) -> Path<'_> {
    Path { from: From::Current, name }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 元側を開くと従属側の名前ができ、元側を閉じると消える。閉じた番号は、両側が閉じるまで使わない。
    #[test]
    fn the_master_makes_the_slave_name(typed in "[a-z]{1,8}", slave_first: bool) {
        let mut files = files();
        files.show_devices(Identity { user: 0, group: 0 }).unwrap();
        let master = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(master), Ok(Some((0, End::Master))));
        prop_assert_eq!(files.open(at(b"/dev/pts/0"), read_write()), Err(Failure::Refused(Refusal::Io)));
        files.terminal(master, |_, pseudo| pseudo.set_locked(false)).unwrap();
        let slave = files.open(at(b"/dev/pts/0"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(slave), Ok(Some((0, End::Slave))));
        let line = [typed.as_bytes(), b"\n"].concat();
        files.terminal(master, |_, pseudo| pseudo.master_write(&line)).unwrap();
        prop_assert!(files.ready(slave).unwrap().read);
        let read = files.terminal(slave, |_, pseudo| pseudo.slave_read(100, Urgency::Waiting)).unwrap();
        prop_assert_eq!(read, Some(Ok(line)));
        let (first, second) = if slave_first { (slave, master) } else { (master, slave) };
        files.close(first).unwrap();
        if !slave_first {
            prop_assert!(files.ready(slave).unwrap().ended);
            prop_assert!(files.open(at(b"/dev/pts/0"), read_write()).is_err());
            let next = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
            prop_assert_eq!(files.terminal_of(next), Ok(Some((1, End::Master))));
            files.close(next).unwrap();
        }
        files.close(second).unwrap();
        prop_assert!(files.open(at(b"/dev/pts/0"), read_write()).is_err());
        let again = files.open(at(b"/dev/ptmx"), read_write()).unwrap();
        prop_assert_eq!(files.terminal_of(again), Ok(Some((0, End::Master))));
    }
}
