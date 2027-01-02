use proptest::prelude::*;

use super::*;
use crate::tests::files;
use crate::{Failure, Identity, LastLink, Open, Path, Process, Refusal};

const SYSTEM: Identity = Identity { user: 0, group: 0 };

/// `path` を読む向きに開く。
fn reading(path: &[u8], files: &mut crate::Files<crate::store::InMemory>) -> Answer<i32> {
    let how = Open { access: Access::Read, status: Status::NONE, create: crate::Create::No, truncate: false, directory: false, link: LastLink::Follow, close_on_exec: false, largest: None, kept: 0 };
    files.open(Path::here(path), how)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 開いて閉じる列のどこでも、記述子の指す名前空間は開いた名前の種類で、閉じた後は開いていない。
    #[test]
    fn a_descriptor_names_the_namespace_it_opened(opened in proptest::collection::vec((0..LINKS.len(), any::<bool>()), 1..12)) {
        let mut files = files();
        files.show_processes(SYSTEM).unwrap();
        let other = reading(b"/proc/uptime", &mut files).unwrap();
        prop_assert_eq!(files.namespace_of(other).unwrap(), None);
        for (at, closes) in opened {
            let (name, space) = LINKS.get(at).copied().unwrap();
            let fd = reading(&[b"/proc/self/ns/".as_slice(), name].concat(), &mut files).unwrap();
            let held = files.namespace_of(fd).unwrap();
            prop_assert_eq!(held, Some(Namespace::initial(space)));
            let again = files.open_namespace(Namespace::initial(space), true).unwrap();
            prop_assert_eq!(files.namespace_of(again).unwrap(), held);
            prop_assert!(files.opened_namespaces(space).contains(&Namespace::initial(space).number));
            files.close(again).unwrap();
            if closes {
                files.close(fd).unwrap();
                prop_assert_eq!(files.namespace_of(fd), Err(Failure::Refused(Refusal::BadDescriptor)));

            }
            files.audit().unwrap();
        }
        let kept: Vec<i32> = (0..64).filter(|&fd| files.namespace_of(fd).is_ok_and(|held| held.is_some())).collect();
        for fd in kept {
            files.close(fd).unwrap();
        }
        for (_, space) in LINKS {
            prop_assert!(files.opened_namespaces(space).is_empty());
        }
    }

    /// 利用者の名前空間に入れると `/proc/self/ns/user` はその番号を指し、写したプロセスも同じものを指す。
    #[test]
    fn a_joined_user_namespace_is_shown(numbers in proptest::collection::vec(1_u32..1000, 1..6), overrides: bool) {
        let mut files = files();
        files.show_processes(SYSTEM).unwrap();
        let held = overrides.then_some(Identity { user: 1000, group: 1000 });
        for number in numbers {
            files.join_user_namespace(Process(2), number, held, SYSTEM).unwrap();
            let shown = files.link_target(Path::here(b"/proc/self/ns/user")).unwrap().into_owned();
            prop_assert_eq!(shown, format!("user:[{number}]").into_bytes());
            files.audit().unwrap();
        }
        let gone = files.join_user_namespace(Process(9), 1, held, SYSTEM);
        prop_assert!(matches!(gone, Err(Failure::Broken(_))));
    }

    /// 時刻の名前空間の二つのリンクは、別々に移る。
    #[test]
    fn the_two_time_links_move_apart(now in 1_u32..1000, later in 1000_u32..2000) {
        let mut files = files();
        files.show_processes(SYSTEM).unwrap();
        let shown = |files: &mut crate::Files<crate::store::InMemory>, name: &[u8]| files.link_target(Path::here(&[b"/proc/self/ns/".as_slice(), name].concat())).unwrap().into_owned();
        files.join_namespace(Process(2), Namespace { space: Space::Time, number: now }, SYSTEM).unwrap();
        files.join_time_for_children(Process(2), Some(later), SYSTEM).unwrap();
        prop_assert_eq!(shown(&mut files, b"time"), format!("time:[{now}]").into_bytes());
        prop_assert_eq!(shown(&mut files, b"time_for_children"), format!("time:[{later}]").into_bytes());
        files.join_time_for_children(Process(2), None, SYSTEM).unwrap();
        prop_assert_eq!(shown(&mut files, b"time_for_children"), format!("time:[{}]", Namespace::initial(Space::Time).number).into_bytes());
        prop_assert_eq!(shown(&mut files, b"time"), format!("time:[{now}]").into_bytes());
        files.audit().unwrap();
    }
}

proptest! {
    /// 番号 1 の生まれる前の `pid_for_children` は指すものが無く、生まれた後はその番号。`pid` は変わらない。
    #[test]
    fn the_unborn_pid_link_points_nowhere(born in 1_u32..1000) {
        let mut files = files();
        files.show_processes(SYSTEM).unwrap();
        let target = |files: &mut crate::Files<crate::store::InMemory>, name: &[u8]| files.link_target(Path::here(&[b"/proc/self/ns/".as_slice(), name].concat())).map(std::borrow::Cow::into_owned);
        let first = format!("pid:[{}]", Namespace::initial(Space::Pid).number).into_bytes();
        files.join_pid_for_children(Process(2), None, SYSTEM).unwrap();
        prop_assert_eq!(target(&mut files, b"pid_for_children"), Err(Failure::Refused(Refusal::NoEntry)));
        prop_assert!(reading(b"/proc/self/ns/pid_for_children", &mut files).is_err());
        files.join_pid_for_children(Process(2), Some(Namespace { space: Space::Pid, number: born }), SYSTEM).unwrap();
        prop_assert_eq!(target(&mut files, b"pid_for_children"), Ok(format!("pid:[{born}]").into_bytes()));
        prop_assert_eq!(target(&mut files, b"pid"), Ok(first));
        files.audit().unwrap();
    }
}
