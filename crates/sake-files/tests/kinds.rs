//! 記述子の指すものの種類ごとの答えと、パイプのページの分かれ方。

#[cfg(test)]
mod common;

#[cfg(test)]
mod kinds {
    mod attributes;
    mod pipes;
    mod holders;

    use std::collections::BTreeMap;

    use proptest::prelude::*;

    use crate::common::{self, OWNER, SYSTEM};
    use sake_files::store::InMemory;
    use sake_files::{Access, Group, Case, Counting, Create, Device, Facts, Failure, Family, Files, Happening, Interest, Kind, LastLink, Links, Mounted, Open, Ownership, Path, Placing, Process, Refusal, RouteKind, Shown, SocketKind, SocketName, Special, Status, Time, Told, Watch, Watchable, outside_number, pipe_number};

    const PAGE: usize = 4096;
    /// パイプのページの数。
    const PAGES: usize = 16;
    const FLAGS: [Status; 6] = [Status::NONBLOCK, Status::APPEND, Status::ASYNC, Status::SYNC, Status::DATA_SYNC, Status::QUIET];

    fn files() -> Files<InMemory> {
        common::files().unwrap()
    }

    const fn how(access: Access, create: Create) -> Open {
        Open { access, status: Status::NONBLOCK, create, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Target {
        File,
        Directory,
        Device(&'static str, Device),
        Told(&'static str, Told),
        Fifo,
        PipeRead,
        PipeWrite,
        Socket(SocketKind),
        Internet(SocketKind),
        Route(RouteKind),
        Counter,
        Outside(u32),
    }

    fn target() -> impl Strategy<Value = Target> {
        let devices = [("null", Device::Null), ("zero", Device::Zero), ("full", Device::Full), ("random", Device::Random), ("urandom", Device::Urandom)];
        let told = [("meminfo", Told::Memory), ("uptime", Told::Uptime), ("self/stat", Told::Status(Process(2))), ("2/cmdline", Told::Arguments(Process(2)))];
        prop_oneof![
            Just(Target::File),
            Just(Target::Directory),
            prop::sample::select(devices.to_vec()).prop_map(|(name, device)| Target::Device(name, device)),
            prop::sample::select(told.to_vec()).prop_map(|(name, told)| Target::Told(name, told)),
            Just(Target::Fifo),
            Just(Target::PipeRead),
            Just(Target::PipeWrite),
            prop::sample::select(vec![SocketKind::Stream, SocketKind::Datagram, SocketKind::Packet]).prop_map(Target::Socket),
            prop::sample::select(vec![SocketKind::Stream, SocketKind::Datagram]).prop_map(Target::Internet),
            prop::sample::select(vec![RouteKind::Raw, RouteKind::Datagram]).prop_map(Target::Route),
            Just(Target::Counter),
            any::<u32>().prop_map(Target::Outside),
        ]
    }

    /// 種類 `target` のものを一つ開く。
    fn opened(files: &mut Files<InMemory>, target: Target) -> i32 {
        match target {
            Target::File => files.open(Path::here(b"file"), how(Access::ReadWrite, Create::Missing(0o644))),
            Target::Directory => files.open(Path::here(b"/"), how(Access::Read, Create::No)),
            Target::Device(name, _) => files.open(Path::here(format!("/dev/{name}").as_bytes()), how(Access::ReadWrite, Create::No)),
            Target::Told(name, _) => files.open(Path::here(format!("/proc/{name}").as_bytes()), how(Access::Read, Create::No)),
            Target::Fifo => {
                files.make_node(Path::here(b"fifo"), Special::Fifo, 0o600).unwrap();
                files.open(Path::here(b"fifo"), how(Access::ReadWrite, Create::No))
            }
            Target::PipeRead => files.pipe().map(|(read, _)| read),
            Target::PipeWrite => files.pipe().map(|(_, write)| write),
            Target::Socket(kind) => files.socket(kind, Status::NONE, false),
            Target::Internet(SocketKind::Datagram) => files.datagram_socket(Status::NONE, false),
            Target::Internet(SocketKind::Stream | SocketKind::Packet) => files.internet_socket(Status::NONE, false),
            Target::Route(kind) => files.route_socket(kind, Status::NONE, false),
            Target::Counter => files.counter(0, Counting::Whole, Status::NONE, false),
            Target::Outside(number) => files.attach(40, number, Access::ReadWrite).map(|()| 40),
        }
        .unwrap()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn a_descriptor_answers_for_its_target(target in target()) {
            let mut files = files();
            let fd = opened(&mut files, target);
            let outside = Failure::Unmeasured(Case::Outside);
            prop_assert_eq!(files.beyond(fd), Ok(if let Target::Outside(number) = target { Some(number) } else { None }));
            prop_assert_eq!(files.device(fd), Ok(if let Target::Device(_, device) = target { Some(device) } else { None }));
            prop_assert_eq!(files.told_read(fd), if let Target::Told(_, told) = target { Some((told, 0)) } else { None });
            prop_assert_eq!(files.flushes(fd), Ok(matches!(target, Target::File | Target::Directory)));
            let mounted = match target {
                Target::File | Target::Directory | Target::Fifo => Ok(Mounted::Root),
                Target::Device(..) => Ok(Mounted::Devices),
                Target::Told(..) => Ok(Mounted::Processes),
                Target::PipeRead | Target::PipeWrite => Ok(Mounted::Pipes),
                Target::Socket(_) | Target::Internet(_) | Target::Route(_) => Ok(Mounted::Sockets),
                Target::Counter => Ok(Mounted::Anonymous),
                Target::Outside(_) => Err(outside),
            };
            let counts = files.volume_open(fd);
            prop_assert_eq!(counts.map(|counts| counts.mounted), mounted);
            if let Ok(counts) = counts {
                let kept = matches!(counts.mounted, Mounted::Root | Mounted::Devices);
                prop_assert_eq!(counts.blocks, if kept { 4096 } else { 0 });
                prop_assert!(counts.free <= counts.blocks && counts.files == counts.blocks);
                prop_assert_eq!(counts.free_files < counts.files, kept);
            }
            let pipe = matches!(target, Target::PipeWrite | Target::Fifo);
            prop_assert_eq!(files.vacancy(fd, 1).map(|room| room.map(|room| room.total)), Ok(pipe.then_some(1)));
            prop_assert_eq!(files.lay(fd, b"a", 0), if pipe { Ok(1) } else { Err(Refusal::BadDescriptor.into()) });
            let mut out = [0; 2];
            prop_assert_eq!(files.look(fd, &mut out), if target == Target::Fifo { Ok(1) } else if target == Target::PipeRead { Err(Refusal::WouldBlock.into()) } else { Err(Refusal::BadDescriptor.into()) });
            let (family, kind) = match target {
                Target::Socket(kind) => (Family::Local, kind),
                Target::Internet(kind) => (Family::Internet, kind),
                Target::Route(kind) => (Family::Route(kind), SocketKind::Datagram),
                Target::File | Target::Directory | Target::Device(..) | Target::Told(..) | Target::Fifo | Target::PipeRead | Target::PipeWrite | Target::Counter | Target::Outside(_) => {
                    prop_assert!(files.socket_facts(fd).is_err());
                    return Ok(());
                }
            };
            prop_assert_eq!(files.socket_facts(fd), Ok(Facts { family, kind, listening: false, reuse: false, group: Group::Alone, keepalive: false, reports: false }));
            if kind == SocketKind::Datagram {
                return Ok(());
            }
            let listened = match family {
                Family::Local => files.bind(fd, SocketName::Abstract(b"x")).and_then(|()| files.listen(fd, 1)),
                Family::Internet => files.internet_listen(fd, 1),
                Family::Route(_) => return Err(TestCaseError::fail("問い合わせのソケットは伝文だけ")),
            };
            prop_assert_eq!(listened, Ok(()));
            prop_assert_eq!(files.set_reuse(fd, true), Ok(()));
            prop_assert_eq!(files.set_keepalive(fd, true), Ok(()));
            prop_assert_eq!(files.socket_facts(fd), Ok(Facts { family, kind, listening: true, reuse: true, group: Group::Alone, keepalive: true, reports: false }));
        }

        /// 権限も持ち主も、開いたものを通して変えると、開いたものの示す所に出る。
        #[test]
        fn rights_and_owners_change_through_a_descriptor(target in target(), mode: u16, user in prop::option::of(999..1002_u32), group in prop::option::of(999..1002_u32)) {
            let mut files = files();
            let fd = opened(&mut files, target);
            files.set_now(Time { seconds: 9, nanos: 0 });
            let shown = |files: &Files<InMemory>| match files.stat_open(fd) {
                Ok(Shown::Node(stat)) => Some((stat.mode, stat.times.changed.seconds)),
                Ok(Shown::Pipe { mode, times, .. } | Shown::Socket { mode, times, .. }) => Some((mode, times.changed.seconds)),
                Ok(Shown::Outside(_) | Shown::Anonymous | Shown::Ring { .. }) | Err(_) => None,
            };
            let before = shown(&files);
            let answer = files.set_mode_open(fd, mode);
            match target {
                Target::File | Target::Directory | Target::Fifo | Target::PipeRead | Target::PipeWrite | Target::Socket(_) | Target::Internet(_) | Target::Route(_) => {
                    prop_assert_eq!(answer, Ok(()));
                    prop_assert_eq!(shown(&files), Some((mode & 0o7777, 9)));
                }
                Target::Device(..) | Target::Told(..) | Target::Counter | Target::Outside(_) => {
                    prop_assert!(answer.is_err());
                    prop_assert_eq!(shown(&files), before);
                }
            }
            let answer = files.set_owner_open(fd, Ownership { user, group });
            match target {
                Target::Device(..) | Target::Told(..) => prop_assert!(answer.is_err() || (user, group) == (None, None)),
                Target::Counter => prop_assert_eq!(answer, Err(Refusal::NotSupported.into())),
                Target::Outside(_) => prop_assert_eq!(answer, Err(Failure::Unmeasured(Case::Outside))),
                Target::File | Target::Directory | Target::Fifo | Target::PipeRead | Target::PipeWrite | Target::Socket(_) | Target::Internet(_) | Target::Route(_) => {
                    let allowed = user.is_none_or(|user| user == OWNER.user) && group.is_none_or(|group| group == OWNER.group);
                    prop_assert_eq!(answer, if allowed { Ok(()) } else { Err(Refusal::NotPermitted.into()) });
                }
            }
        }

        /// 読んだことにするのは、読むのと同じだけ時刻を進める。
        #[test]
        fn noticing_leaves_the_mark_of_a_read(target in target(), quiet: bool, seconds in 0..200_000_i64) {
            let mut files = files();
            let fd = opened(&mut files, target);
            if target == Target::File {
                prop_assert_eq!(files.write(fd, b"abc"), Ok(()));
            }
            if quiet {
                files.set_status(fd, Status::QUIET).unwrap();
            }
            files.set_now(Time { seconds, nanos: 0 });
            let mut read = files.clone();
            prop_assert_eq!(files.notice(fd), Ok(()));
            let accessed = |files: &Files<InMemory>| match files.stat_open(fd) {
                Ok(Shown::Node(stat)) => Some(stat.times.accessed.seconds),
                Ok(Shown::Pipe { .. } | Shown::Socket { .. } | Shown::Outside(_) | Shown::Anonymous | Shown::Ring { .. }) | Err(_) => None,
            };
            if target == Target::File {
                prop_assert_eq!(read.read(fd, &mut [0; 1]), Ok(0));
                prop_assert_eq!(accessed(&files), accessed(&read));
                prop_assert_eq!(accessed(&files), Some(if quiet { 5 } else { seconds }));
            }
            prop_assert_eq!(files.audit(), Ok(()));
        }

        /// ホストの待ち受けは、使える名前だけで立ち、断られれば何も残さない。
        #[test]
        fn a_host_listens_on_a_free_name(taken: bool, hidden: bool) {
            let mut files = files();
            let name = if hidden { SocketName::Abstract(b"x") } else { SocketName::File(b"/x") };
            if taken {
                let fd = files.socket(SocketKind::Stream, Status::NONE, false).unwrap();
                files.bind(fd, name).unwrap();
            }
            let before = files.sockets();
            let listener = files.host_listen(name);
            prop_assert_eq!(listener.is_ok(), !taken);
            prop_assert_eq!(files.hosting(), !taken);
            match listener {
                Ok(listener) => {
                    let fd = files.socket(SocketKind::Stream, Status::NONE, false).unwrap();
                    prop_assert_eq!(files.connect(fd, name), Ok(()));
                    prop_assert_eq!(files.host_unlisten(listener), Ok(()));
                }
                Err(failure) => {
                    prop_assert_eq!(failure, Failure::Refused(Refusal::AddressInUse));
                    prop_assert_eq!(files.sockets(), before);
                }
            }
            prop_assert_eq!(files.audit(), Ok(()));
        }

        #[test]
        fn flags_read_by_a_table_and_leave_one_by_one(chosen in prop::array::uniform6(any::<bool>()), stray: u32, removed in prop::array::uniform6(any::<bool>())) {
            let bits = [1_u32 << 3, 1 << 9, 1 << 31, 1, 1 << 17, 1 << 20];
            let table: Vec<(u32, Status)> = bits.into_iter().zip(FLAGS).collect();
            let known = bits.iter().fold(0, |all, bit| all | bit);
            let flags = bits.iter().zip(chosen).fold(stray & !known, |all, (bit, on)| if on { all | bit } else { all });
            let status = Status::from_bits(flags, &table);
            let less = FLAGS.iter().zip(removed).filter(|(_, gone)| *gone).fold(status, |all, (flag, _)| all.without(*flag));
            for ((flag, on), gone) in FLAGS.into_iter().zip(chosen).zip(removed) {
                prop_assert_eq!(status.has(flag), on);
                prop_assert_eq!(less.has(flag), on && !gone);
            }
        }

        /// パイプの番号も、外のものの番号も、番号ごとに違い、0 (inode が無い) にならない。
        #[test]
        fn shown_numbers_are_never_zero(one in 0..u64::MAX - 4, two in 0..u64::MAX - 4, outside: u32) {
            prop_assert_eq!(pipe_number(one) == pipe_number(two), one == two);
            prop_assert!(pipe_number(one) > one && pipe_number(one) != 0);
            prop_assert_eq!(outside_number(outside).checked_sub(1), Some(outside.into()));
        }
    }

    /// 装置の名前は全て文字の装置で、開いた記述子の名前は `/proc/self/fd` を指す。
    #[test]
    fn device_names_are_shown() {
        let mut files = files();
        for name in ["null", "zero", "full", "random", "urandom"] {
            let stat = files.stat(Path::here(format!("/dev/{name}").as_bytes()), Links::Follow).unwrap();
            assert!(matches!(stat.kind, Kind::Device(_)), "{name}");
            assert_eq!((stat.mode, stat.owner), (0o666, SYSTEM));
        }
        for (name, to) in [("fd", "/proc/self/fd"), ("stdin", "/proc/self/fd/0"), ("stdout", "/proc/self/fd/1"), ("stderr", "/proc/self/fd/2")] {
            assert_eq!(files.link_target(Path::here(format!("/dev/{name}").as_bytes())).unwrap(), to.as_bytes());
        }
    }

}
