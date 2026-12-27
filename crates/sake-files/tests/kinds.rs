//! 記述子の指すものの種類ごとの答えと、パイプのページの分かれ方。

#[cfg(test)]
mod kinds {
    use std::collections::{BTreeMap, VecDeque};

    use proptest::prelude::*;
    use sake_files::store::InMemory;
    use sake_files::{Access, Case, Counting, Create, Device, Facts, Failure, Family, Files, Happening, Identity, Interest, Kind, LastLink, Mounted, Open, Ownership, Path, Placing, Process, Refusal, Replace, RouteKind, Rules, Shown, SocketKind, SocketName, Special, Start, Status, Time, Told, Watch, Watchable, outside_number, pipe_number};

    const PAGE: usize = 4096;
    /// パイプのページの数。
    const PAGES: usize = 16;
    const OWNER: Identity = Identity { user: 1000, group: 1000 };
    const SYSTEM: Identity = Identity { user: 0, group: 0 };
    const FLAGS: [Status; 6] = [Status::NONBLOCK, Status::APPEND, Status::ASYNC, Status::SYNC, Status::DATA_SYNC, Status::QUIET];

    fn files() -> Files<InMemory> {
        let start = Start { process: Process(2), identity: OWNER, root: OWNER, mode: 0o700, mask: 0o022, descriptors: 64, now: Time { seconds: 5, nanos: 0 } };
        let mut files = Files::new(Rules::LINUX, start, InMemory::new(1 << 24));
        files.show_devices(SYSTEM).unwrap();
        files.show_processes(SYSTEM).unwrap();
        files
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
            prop_assert_eq!(files.socket_facts(fd), Ok(Facts { family, kind, listening: false, reuse: false, keepalive: false, reports: false }));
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
            prop_assert_eq!(files.socket_facts(fd), Ok(Facts { family, kind, listening: true, reuse: true, keepalive: true, reports: false }));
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
                Ok(Shown::Outside(_) | Shown::Anonymous) | Err(_) => None,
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
                Ok(Shown::Pipe { .. } | Shown::Socket { .. } | Shown::Outside(_) | Shown::Anonymous) | Err(_) => None,
            };
            if target == Target::File {
                prop_assert_eq!(read.read(fd, &mut [0; 1]), Ok(0));
                prop_assert_eq!(accessed(&files), accessed(&read));
                prop_assert_eq!(accessed(&files), Some(if quiet { 5 } else { seconds }));
            }
            prop_assert_eq!(files.audit(), Ok(()));
        }

        /// 書いた分は空きの答えの通りに入り、置いたページには後の書き込みが続かず、読むと書いた順に出る。
        #[test]
        fn a_pipe_counts_its_pages(edge in prop::option::of((4060..PAGE, 1..40_usize, 1..40_usize)), rest in prop::collection::vec((0..4_u8, prop_oneof![0..40_usize, 4000..4200_usize, 0..70_000_usize], 0..5000_u64), 0..24)) {
            let mut files = files();
            let (read, write) = files.pipe().unwrap();
            // (残っている長さ、後ろに書ける長さ)
            let mut pages: VecDeque<(usize, usize)> = VecDeque::new();
            let mut inside: VecDeque<u8> = VecDeque::new();
            let mut byte = 0_u8;
            // 一つのページの終わりの近くで、読んでから書き足す。
            let edge = edge.map(|(filled, read, more)| [(0, filled, 0), (3, read, 0), (0, more, 0)]);
            for (kind, len, at) in edge.into_iter().flatten().chain(rest) {
                byte = byte.wrapping_add(1);
                let data = vec![byte; len];
                let free = PAGES.saturating_sub(pages.len());
                match kind {
                    0 => {
                        let odd = len % PAGE;
                        let merged = if pages.back().is_some_and(|(_, room)| *room >= odd) { odd } else { 0 };
                        let total = merged.saturating_add(len.saturating_sub(merged).min(free.saturating_mul(PAGE)));
                        let Ok(Some(room)) = files.vacancy(write, len) else { return Err(TestCaseError::fail("空きが無い")) };
                        prop_assert_eq!(room.total, total);
                        // 途中までしか触れられなければ、写し終えたページの分だけが入る。
                        let reached = usize::try_from(at).unwrap();
                        let whole = room.whole(reached);
                        let past = reached.checked_sub(merged);
                        prop_assert_eq!(whole, past.map_or(0, |past| total.min(merged.saturating_add(past.saturating_sub(past % PAGE)))));
                        let put = data.get(..total).unwrap_or_default();
                        prop_assert_eq!(files.write_part(write, put, len), Ok(()));
                        if total < len {
                            prop_assert_eq!(files.write(write, &data), Err(Refusal::WouldBlock.into()));
                        }
                        inside.extend(put);
                        if let Some((held, room)) = pages.back_mut() {
                            (*held, *room) = (held.saturating_add(merged), room.saturating_sub(merged));
                        }
                        pages.extend(put[merged..].chunks(PAGE).map(|chunk| (chunk.len(), PAGE.saturating_sub(chunk.len()))));
                    }
                    1 => {
                        let first = PAGE.saturating_sub(usize::try_from(at).unwrap() % PAGE);
                        let (head, rest) = data.split_at(first.min(len));
                        let laid: Vec<&[u8]> = std::iter::once(head).chain(rest.chunks(PAGE)).filter(|page| !page.is_empty()).take(free).collect();
                        prop_assert_eq!(files.lay(write, &data, at), Ok(laid.concat().len()));
                        inside.extend(laid.concat());
                        pages.extend(laid.iter().map(|page| (page.len(), 0)));
                    }
                    2 => {
                        let mut out = vec![0; len];
                        let expected: Vec<u8> = inside.iter().copied().take(len.min(pages.front().map_or(0, |(held, _)| *held))).collect();
                        let blocks = inside.is_empty() && len > 0;
                        prop_assert_eq!(files.look(read, &mut out).map(|count| out[..count].to_vec()), if blocks { Err(Refusal::WouldBlock.into()) } else { Ok(expected) });
                    }
                    _ => {
                        let mut out = vec![0; len];
                        let mut left = len.min(inside.len());
                        let expected: Vec<u8> = inside.drain(..left).collect();
                        let blocks = pages.is_empty() && len > 0;
                        prop_assert_eq!(files.read(read, &mut out).map(|count| out[..count].to_vec()), if blocks { Err(Refusal::WouldBlock.into()) } else { Ok(expected) });
                        while let Some((held, _)) = pages.front_mut() {
                            if left < *held {
                                *held = held.saturating_sub(left);
                                break;
                            }
                            left = left.saturating_sub(*held);
                            pages.pop_front();
                        }
                    }
                }
                prop_assert_eq!(files.queued(read), Some(inside.len()));
                prop_assert_eq!(files.audit(), Ok(()));
            }
        }

        /// 様子のファイルの位置は、読んだと知らせた分だけ進む。
        #[test]
        fn told_files_move_by_what_was_passed(counts in prop::collection::vec(prop_oneof![0..50_u64, any::<u64>()], 0..6)) {
            let mut files = files();
            let fd = opened(&mut files, Target::Told("meminfo", Told::Memory));
            let mut at = 0_i64;
            for count in counts {
                let next = i64::try_from(count).ok().and_then(|count| at.checked_add(count));
                prop_assert_eq!(files.told_passed(fd, count), next.map(|_| ()).ok_or(Refusal::Invalid.into()));
                at = next.unwrap_or(at);
                prop_assert_eq!(files.told_read(fd), Some((Told::Memory, at.unsigned_abs())));
                prop_assert_eq!(files.position(fd), Ok(at));
            }
        }

        /// 子は、分かれたときの自分の値を持ち続ける。
        #[test]
        fn holdings_stay_with_their_process(mask in 0..0o1000_u16, other in 0..0o1000_u16, extra in 0..60_i32) {
            let mut files = files();
            files.umask(mask);
            let before = files.holdings(Process(2));
            prop_assert_eq!(before.map(|(mask, _)| mask), Some(mask));
            prop_assert_eq!(files.holdings(Process(3)), None);
            prop_assert_eq!(files.fork(Process(3)), Ok(()));
            prop_assert_eq!(files.switch(Process(3)), Ok(()));
            files.umask(other);
            files.attach(extra, 1, Access::Read).unwrap();
            prop_assert_eq!(files.holdings(Process(2)), before);
            let (shown, size) = files.holdings(Process(3)).unwrap_or_default();
            prop_assert_eq!(shown, other);
            prop_assert!(size.is_power_of_two() || size.is_multiple_of(64));
            prop_assert!(size > extra.unsigned_abs());
        }

        /// 今の場所の名前は、たどった部分を並べたもの。届くかは、最後の名前を問わない。
        #[test]
        fn the_current_place_is_the_way_there(parts in prop::collection::vec("[a-c]{1,3}", 0..5), missing in 0..6_usize) {
            let mut files = files();
            for part in &parts {
                files.make_directory(Path::here(part.as_bytes()), 0o755).unwrap();
                files.enter(Path::here(part.as_bytes())).unwrap();
            }
            let place = format!("/{}", parts.join("/"));
            prop_assert_eq!(files.current(), Ok(place.clone().into_bytes()));
            let mut asked = parts.clone();
            asked.insert(missing.min(parts.len()), "zz".to_owned());
            let last = missing >= parts.len();
            let path = format!("/{}", asked.join("/"));
            prop_assert_eq!(files.reaches(Path::here(path.as_bytes())), if last { Ok(()) } else { Err(Refusal::NoEntry.into()) });
            prop_assert_eq!(files.stat(Path::here(path.as_bytes()), true).map(|_| ()), Err(Refusal::NoEntry.into()));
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
            let stat = files.stat(Path::here(format!("/dev/{name}").as_bytes()), true).unwrap();
            assert!(matches!(stat.kind, Kind::Device(_)), "{name}");
            assert_eq!((stat.mode, stat.owner), (0o666, SYSTEM));
        }
        for (name, to) in [("fd", "/proc/self/fd"), ("stdin", "/proc/self/fd/0"), ("stdout", "/proc/self/fd/1"), ("stderr", "/proc/self/fd/2")] {
            assert_eq!(files.link_target(Path::here(format!("/dev/{name}").as_bytes())).unwrap(), to.as_bytes());
        }
    }

    const NAMES: [&[u8]; 3] = [b"user.a", b"user.bb", b"user.c"];

    /// 置くか除く一回の操作。
    #[derive(Clone, Debug)]
    enum Change {
        Set { name: usize, value: Vec<u8>, create: bool, replace: bool },
        Remove { name: usize },
    }

    fn change() -> impl Strategy<Value = Change> {
        let set = (0..NAMES.len(), prop::collection::vec(any::<u8>(), 0..8), any::<bool>(), any::<bool>()).prop_map(|(name, value, create, replace)| Change::Set { name, value, create, replace });
        prop_oneof![3 => set, 1 => (0..NAMES.len()).prop_map(|name| Change::Remove { name })]
    }

    /// 使う人の持つファイル `file` のある機械。
    fn with_file() -> Result<(Files<InMemory>, i32), Failure> {
        let mut files = files();
        let fd = files.open(Path::here(b"/file"), how(Access::Write, Create::Missing(0o600)))?;
        Ok((files, fd))
    }

    /// 置いてある属性の全て。
    fn held(files: &mut Files<InMemory>) -> Result<BTreeMap<Vec<u8>, Vec<u8>>, Failure> {
        let of = files.carrier(Path::here(b"/file"), true)?;
        let names = files.attribute_names(of)?;
        names.split(|byte| *byte == 0).filter(|name| !name.is_empty()).map(|name| Ok((name.to_vec(), files.attribute(of, name)?.to_vec()))).collect()
    }

    proptest! {
        #[test]
        fn user_attributes_come_back(changes in prop::collection::vec(change(), 0..24)) {
            let (mut files, fd) = with_file().unwrap();
            let of = files.carrier(Path::here(b"/file"), true).unwrap();
            let opened = files.carrier_open(fd).unwrap();
            let mut model: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
            for change in changes {
                match change {
                    Change::Set { name, value, create, replace } => {
                        let name = NAMES[name];
                        let wanted = if create && model.contains_key(name) {
                            Err(Refusal::Exists.into())
                        } else if replace && !model.contains_key(name) {
                            Err(Refusal::NoData.into())
                        } else {
                            model.insert(name.to_vec(), value.clone());
                            Ok(())
                        };
                        prop_assert_eq!(files.set_attribute(of, name, &value, Placing { create, replace }), wanted);
                    }
                    Change::Remove { name } => {
                        let name = NAMES[name];
                        let wanted = if model.remove(name).is_some() { Ok(()) } else { Err(Refusal::NoData.into()) };
                        prop_assert_eq!(files.remove_attribute(of, name), wanted);
                    }
                }
                prop_assert_eq!(held(&mut files), Ok(model.clone()));
                // (開いたものと名前は、同じ属性を見る)
                prop_assert_eq!(files.attribute_names(opened), files.attribute_names(of));
            }
        }

        #[test]
        fn a_refused_change_keeps_the_value(name in prop_oneof![Just(&b"user."[..]), Just(&b"trusted.a"[..]), Just(&b"security.a"[..]), Just(&b"system.other"[..]), Just(&b"other.a"[..])]) {
            let (mut files, _) = with_file().unwrap();
            let of = files.carrier(Path::here(b"/file"), true).unwrap();
            files.set_attribute(of, b"user.a", b"kept", Placing { create: false, replace: false }).unwrap();
            let before = held(&mut files).unwrap();
            let placed = files.set_attribute(of, name, b"x", Placing { create: false, replace: false });
            let removed = files.remove_attribute(of, name);
            prop_assert_eq!((placed.is_err(), removed.is_err()), (true, true));
            prop_assert_eq!(held(&mut files), Ok(before));
        }
    }

    proptest! {
        #[test]
        fn a_mapped_file_is_named_after_each_rename(names in prop::collection::vec("[a-z]{1,6}", 1..6), unlinked in any::<bool>()) {
            let (mut files, fd) = with_file().map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            let file = files.keep_mapped_open(fd).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            let file = file.ok_or_else(|| TestCaseError::fail("no name"))?;
            prop_assert_eq!(files.keep_mapped_open(fd), Ok(Some(file)));
            let inode = files.mapped(file).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?.inode;
            let mut at = b"/file".to_vec();
            for name in names {
                let to = [b"/".as_slice(), name.as_bytes()].concat();
                prop_assert_eq!(files.rename(Path::here(&at), Path::here(&to), Replace::Over), Ok(()));
                at = to;
                let mapped = files.mapped(file).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
                prop_assert_eq!((mapped.name, mapped.inode), (at.clone(), inode));
            }
            prop_assert_eq!(files.close(fd), Ok(()));
            if unlinked {
                prop_assert_eq!(files.unlink(Path::here(&at)), Ok(()));
                at.extend_from_slice(b" (deleted)");
            }
            let mapped = files.mapped(file).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            prop_assert_eq!((mapped.name, mapped.inode), (at, inode));
        }
    }

    proptest! {
        #[test]
        fn a_watched_counter_is_told_after_each_addition(added in prop::collection::vec(0_u64..3, 0..8), edge in any::<bool>()) {
            let mut files = files();
            let counter = files.counter(0, Counting::Whole, Status::NONE, false).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            let epoll = files.epoll_open(false).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            let watch = Watch { epoll, fd: counter };
            prop_assert_eq!(files.is_epoll(epoll), Ok(true));
            prop_assert_eq!(files.is_epoll(counter), Ok(false));
            prop_assert_eq!(files.watchable(counter), Ok(Watchable::Yes));
            prop_assert_eq!(files.watchable(epoll), Ok(Watchable::Unheld));
            let bits = |happening: Happening| u32::from(happening.ready.read);
            let interest = Interest { events: 1 | if edge { 1 << 31 } else { 0 }, data: 7 };
            prop_assert_eq!(files.epoll_set(watch, interest, bits), Ok(()));
            prop_assert_eq!(files.epoll_holds(watch), Ok(true));
            let mut held = 0_u64;
            for value in added {
                prop_assert_eq!(files.add_count(counter, value), Ok(()));
                held = held.saturating_add(value);
                prop_assert_eq!(files.epoll_pending(epoll, bits), Ok(held > 0));
                let told = files.epoll_harvest(epoll, 4, bits).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
                let expected: Vec<Interest> = if held > 0 { vec![Interest { events: 1, data: 7 }] } else { Vec::new() };
                prop_assert_eq!(told, expected);
                prop_assert_eq!(files.epoll_pending(epoll, bits), Ok(held > 0 && !edge));
            }
            prop_assert_eq!(files.epoll_delete(watch), Ok(()));
            prop_assert_eq!(files.epoll_holds(watch), Ok(false));
        }
    }
}
