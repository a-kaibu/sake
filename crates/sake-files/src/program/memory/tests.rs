use proptest::prelude::*;

use crate::tests::files;
use crate::{Identity, LastLink, Open, Path, Process, Status};
use crate::Access;

const SYSTEM: Identity = Identity { user: 0, group: 0 };

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// `mem` の記述子は、`execve` の度に今の空間でなくなり、開き直すと今の空間になる。
    #[test]
    fn a_descriptor_keeps_the_space_it_opened(executes in proptest::collection::vec(any::<bool>(), 1..10)) {
        let mut files = files();
        files.show_processes(SYSTEM).unwrap();
        let mut held: Vec<(i32, bool)> = Vec::new();
        let how = Open { access: Access::ReadWrite, status: Status::NONE, create: crate::Create::No, truncate: false, directory: false, link: LastLink::Follow, close_on_exec: false, largest: None, kept: 0 };
        for replaced in executes {
            if replaced {
                files.renew_address_space(Process(2), SYSTEM).unwrap();
                for entry in &mut held {
                    entry.1 = false;
                }
            }
            let fd = files.open(Path::here(b"/proc/self/mem"), how).unwrap();
            held.push((fd, true));
            for &(fd, current) in &held {
                let space = files.address_space(fd).unwrap();
                prop_assert_eq!((space.process, space.current, space.offset), (Process(2), current, 0));
            }
            files.audit().unwrap();
        }
    }
}
