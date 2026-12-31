//! ptrace: 追う側と追われる側の場面 (guest/linux/ptrace.c) を、本物と sake で比べる。

use sake_core::exec::Reference;
use sake_linux::machine::I386;
use sake_linux::stack::Identity;
use sake_testkit::linux;

use super::{ENVIRONMENT, SLICES, STEPS, Start, on, place, reading, sliced};

/// 場面の名前。`executing` は、特権の利用者の execve が止まるので別。
const SCENES: [&str; 11] = ["errors", "stops", "delivery", "calls", "memory", "steps", "faults", "interrupted", "waits", "leaving", "gone"];

#[test]
fn ptrace_behaves_like_linux() {
    let guest = place(linux::PTRACE).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        guest.compare(&["executing"], &[]).unwrap();
    }
}

/// 追う側と追われる側の順番をどこで替えても、同じ答えになる。
#[test]
fn ptrace_does_not_depend_on_where_the_turns_change() {
    let guest = place(linux::PTRACE).unwrap();
    for scene in SCENES {
        let identity = Identity { user: 1000, group: 1000, process: 100, parent: 99, process_group: 100, session: 99 };
        let start = Start { path: &guest.path, exe: &guest.exe, arguments: &[scene], environment: &ENVIRONMENT, identity, input: &[], libraries: &[] };
        let wanted = on(I386::new(&mut Reference), &start, reading().unwrap(), STEPS).unwrap();
        for slice in SLICES {
            let mut reference = Reference;
            let seen = sliced(I386::new(&mut reference), &start, reading().unwrap(), STEPS, slice).unwrap();
            assert_eq!(seen, wanted, "{scene} を {slice} 命令ごとに替える");
        }
    }
}
