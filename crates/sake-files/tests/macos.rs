//! 本物の macOS 26 が 14,509 件の操作の列に出した答えと比べる。
//!
//! tests/macos のファイルは komodaru/kikizake の mac/cases と mac/golden から、`case 名前` と `操作 = 答え` の行に
//! まとめたもの。どの列も、権限 0700 の空のディレクトリから、記述子 0・1・2 だけが開いた普通の利用者として始まる。
//! 答えは、成功ならその値、失敗なら `errno` とその番号。

#[cfg(test)]
mod macos {
    use sake_ordered::BTreeSet;
    use std::fmt::Write as _;

    use proptest::prelude::*;
    use sake_files::store::{InMemory, Side, Space, Store, StoreError};
    use sake_files::{Access, Case, Answer, Create, Failure, Files, From, Identity, Kind, LastLink, Open, Path, Process, Refusal, Replace, Rules, Shown, Start, Stamp, Stat, Status, Time, Times, Touch, Watched, Whence};

    const SUITES: [&str; 5] = [
        include_str!("macos/open.txt"),
        include_str!("macos/names.txt"),
        include_str!("macos/descriptors.txt"),
        include_str!("macos/rights.txt"),
        include_str!("macos/programs.txt"),
    ];

    /// 四つの時刻を変える呼び出しと、utimes の列。
    const TIMES: &str = include_str!("macos/times.txt");
    /// 列の始まりの秒。`tick` で一秒進む。記録の `old` はこれより前。
    const EPOCH: i64 = 1_000_000_000;
    /// 穴のあるファイルの塊の列。
    const SPACE: &str = include_str!("macos/space.txt");
    /// 列挙の列のうち、ASCII でない名前に当たるものの数。
    const NAMES_UNMEASURED: usize = 44;
    /// ディレクトリの列挙の列。
    const LISTS: &str = include_str!("macos/lists.txt");

    /// 本物の利用者。試験のディレクトリのグループには入っていない。
    const USER: Identity = Identity { user: 501, group: 20 };

    fn room() -> InMemory {
        InMemory::new(1 << 24)
    }

    fn system<S: Store>(store: S) -> Files<S> {
        let start = Start { process: Process(2), identity: USER, root: Identity { user: 501, group: 0 }, mode: 0o700, mask: 0o022, descriptors: 64, now: Time { seconds: EPOCH - 1, nanos: 0 } };
        let mut files = Files::new(Rules::MACOS, start, store);
        for fd in 0..3 {
            files.attach(fd, 7, Access::ReadWrite).unwrap();
        }
        files.set_now(Time { seconds: EPOCH, nanos: 0 });
        files
    }

    fn errno(refusal: Refusal) -> u8 {
        match refusal {
            Refusal::NotPermitted => 1,
            Refusal::NoEntry => 2,
            Refusal::Io => 5,
            Refusal::NothingThere => 6,
            Refusal::BadDescriptor => 9,
            Refusal::Denied => 13,
            Refusal::Exists => 17,
            Refusal::Busy => 16,
            Refusal::NotDirectory => 20,
            Refusal::IsDirectory => 21,
            Refusal::Invalid => 22,
            Refusal::TooManyOpen => 24,
            Refusal::Running => 26,
            Refusal::NoDevice => 19,
            Refusal::NotSocket => 38,
            Refusal::MessageTooLong => 40,
            Refusal::NotConnected => 57,
            Refusal::ConnectionRefused => 61,
            Refusal::TimedOut => 60,
            Refusal::HostUnreachable => 65,
            Refusal::AlreadyConnected => 56,
            Refusal::AddressInUse => 48,
            Refusal::AddressNotAvailable => 49,
            Refusal::NetworkUnreachable => 51,
            Refusal::InProgress => 36,
            Refusal::AlreadyInProgress => 37,
            Refusal::ConnectionAborted => 53,
            Refusal::NoDestination => 39,
            Refusal::WrongType => 41,
            Refusal::ConnectionReset => 54,
            Refusal::FileTooLarge => 27,
            Refusal::NoSpace => 28,
            Refusal::NotSeekable => 29,
            Refusal::NoReader => 32,
            Refusal::WouldBlock => 35,
            Refusal::TooManyLinks => 62,
            Refusal::TooLong => 63,
            Refusal::NotEmpty => 66,
            Refusal::NotSupported => 45,
            Refusal::Overflow => 84,
            Refusal::NoData => 93,
        }
    }

    const STATUS: [(u32, Status); 5] = [(4, Status::NONBLOCK), (8, Status::APPEND), (0x40, Status::ASYNC), (0x80, Status::SYNC), (0x40_0000, Status::DATA_SYNC)];

    fn status(flags: u32) -> Status {
        STATUS.iter().filter(|(bit, _)| flags & bit != 0).fold(Status::NONE, |all, (_, one)| all.with(*one))
    }

    fn number(word: &str) -> i64 {
        let (digits, negative) = word.strip_prefix('-').map_or((word, false), |digits| (digits, true));
        let (digits, base) = match digits.strip_prefix("0x") {
            Some(digits) => (digits, 16),
            None if digits.len() > 1 && digits.starts_with('0') => (digits, 8),
            None => (digits, 10),
        };
        let size = i128::from(u64::from_str_radix(digits, base).unwrap());
        i64::try_from(if negative { 0_i128.saturating_sub(size) } else { size }).unwrap()
    }

    fn small<T: TryFrom<i64, Error: std::fmt::Debug>>(word: &str) -> T {
        T::try_from(number(word)).unwrap()
    }

    fn name(word: &str) -> &[u8] {
        if word == "''" { b"" } else { word.as_bytes() }
    }

    fn here(word: &str) -> Path<'_> {
        Path::here(name(word))
    }

    fn open<S: Store>(files: &mut Files<S>, path: &str, flags: u32, mode: u16) -> Answer<i32> {
        let access = match flags & 3 {
            0 => Access::Read,
            1 => Access::Write,
            2 => Access::ReadWrite,
            _ => return Err(Refusal::Invalid.into()),
        };
        let create = match (flags & 0x200 != 0, flags & 0x800 != 0) {
            (false, _) => Create::No,
            (true, false) => Create::Missing(mode),
            (true, true) => Create::New(mode),
        };
        let link = if flags & 0x100 != 0 { LastLink::Refuse } else if flags & 0x20_0000 != 0 { LastLink::Open } else { LastLink::Follow };
        files.open(here(path), Open { access, status: status(flags), create, link, truncate: flags & 0x400 != 0, directory: flags & 0x10_0000 != 0, largest: None, close_on_exec: flags & 0x100_0000 != 0, kept: 0 })
    }

    fn fcntl<S: Store>(files: &mut Files<S>, fd: i32, command: i64, value: i64) -> Answer<i64> {
        match command {
            0 | 67 => files.duplicate(fd, i32::try_from(value).unwrap().., command == 67).map(i64::from),
            1 => files.closes_on_exec(fd).map(i64::from),
            2 => files.set_close_on_exec(fd, value & 1 != 0).map(|()| 0),
            3 => {
                let opened = files.opened(fd)?;
                let access = match opened.access {
                    Access::Read | Access::Path => 0,
                    Access::Write => 1,
                    Access::ReadWrite => 2,
                };
                let status: u32 = STATUS.iter().filter(|(_, one)| opened.status.has(*one)).map(|(bit, _)| bit).sum();
                Ok(i64::from(access | status | if opened.written { 0x1_0000 } else { 0 }))
            }
            // (FFLAGS は、変えられる旗を取り出す前に 1 を足す)
            4 => files.set_status(fd, status(u32::try_from(value & 0xFFFF_FFFF).unwrap().wrapping_add(1))).map(|()| 0),
            _ => Err(match files.stat_open(fd)? {
                Shown::Node(_) | Shown::Socket { .. } | Shown::Anonymous => Failure::Unmeasured(sake_files::Case::Outside),
                Shown::Pipe { .. } | Shown::Outside(_) => Refusal::BadDescriptor.into(),
            }),
        }
    }

    fn bytes(got: &[u8]) -> String {
        got.iter().fold(format!("{} ", got.len()), |mut shown, byte| {
            write!(shown, "{byte:02x}").unwrap();
            shown
        })
    }

    fn stat(stat: Stat) -> String {
        let kind = match stat.kind {
            Kind::File => 0o100_000,
            Kind::Directory => 0o040_000,
            Kind::Link => 0o120_000,
            Kind::Device(_) => 0o020_000,
            Kind::Fifo => 0o010_000,
            Kind::Socket => 0o140_000,
        };
        format!("0 mode 0{:o} links {} size {}", kind | u32::from(stat.mode), stat.links, stat.size)
    }

    /// getdirentries64 の答え。d_seekoff は APFS では 0。番号が名前の指すものの番号かも示す。
    fn list<S: Store>(files: &mut Files<S>, fd: i32, size: usize) -> Answer<String> {
        let listed = files.read_directory(fd, size)?;
        let bytes: usize = listed.entries.iter().map(|entry| entry.length).sum();
        let mut shown = format!("{bytes} at {}", listed.position);
        for entry in listed.entries {
            let kind = match entry.kind {
                Kind::Directory => 4,
                Kind::File => 8,
                Kind::Link => 10,
                Kind::Device(_) => 2,
                Kind::Fifo => 1,
                Kind::Socket => 12,
            };
            let name = String::from_utf8(entry.name.into()).unwrap();
            let same = match files.stat(Path { from: From::Open(fd), name: name.as_bytes() }, false) {
                Ok(stat) if stat.number == entry.number => "same",
                Ok(_) => "other",
                Err(_) => "gone",
            };
            write!(shown, " [{} 0 {kind} {name} {same}]", entry.length).unwrap();
        }
        if let Some(end) = listed.end {
            write!(shown, " flags {}", u8::from(end)).unwrap();
        }
        Ok(shown)
    }

    fn done(answer: Answer<()>) -> Answer<String> {
        answer.map(|()| "0".to_owned())
    }

    fn fill(count: &str, read: impl FnOnce(&mut [u8]) -> Answer<usize>) -> Answer<String> {
        let mut out = vec![0; small::<usize>(count)];
        read(&mut out).map(|got| bytes(&out[..got]))
    }

    /// 時刻の書き方: この列の `tick` の番号、列より前なら `old`、時計の出しようのない時刻はそのまま。
    fn shown_times(times: Times, clock: i64) -> String {
        let shown = |time: Time| {
            if time.seconds < 978_307_200 || time.seconds > 3_155_760_000_000 || time.seconds > clock {
                format!("={}.{}", time.seconds, time.nanos)
            } else if time.seconds < EPOCH {
                "old".to_owned()
            } else {
                time.seconds.saturating_sub(EPOCH).to_string()
            }
        };
        format!("0 a {} m {} c {} b {}", shown(times.accessed), shown(times.modified), shown(times.changed), shown(times.born))
    }

    /// utimes の四つの数の時刻。マイクロ秒はどの数でもよく、ナノ秒の 64 ビットに収まる所で止まる。
    fn touched([a, au, m, mu]: [&str; 4]) -> Touch {
        let at = |seconds: &str, micros: &str| {
            let nanos = number(seconds).saturating_mul(1_000_000_000).saturating_add(number(micros).saturating_mul(1000));
            Stamp::At(Time { seconds: nanos.div_euclid(1_000_000_000), nanos: u32::try_from(nanos.rem_euclid(1_000_000_000)).unwrap() })
        };
        Touch { accessed: at(a, au), modified: at(m, mu) }
    }

    fn call<S: Store>(files: &mut Files<S>, words: &[&str], clock: i64) -> Answer<String> {
        match *words {
            ["read", fd, count] => fill(count, |out| files.read(small(fd), out)),
            ["pread", fd, count, at] => fill(count, |out| files.read_at(small(fd), out, number(at))),
            ["write", fd, data] => files.write(small(fd), name(data)).map(|()| name(data).len().to_string()),
            ["pwrite", fd, data, at] => files.write_at(small(fd), name(data), number(at)).map(|()| name(data).len().to_string()),
            ["open", path, flags, mode] => open(files, path, small(flags), small(mode)).map(|fd| fd.to_string()),
            ["close", fd] => done(files.close(small(fd))),
            ["link", from, to] => done(files.link(here(from), true, here(to))),
            ["unlink", path] => done(files.unlink(here(path))),
            ["chdir", path] => done(files.enter(here(path))),
            ["chmod", path, mode] => done(files.set_mode(here(path), small(mode))),
            ["access", path, want] => done(files.may(here(path), u16::try_from(number(want) & 7).unwrap())),
            ["dup", fd] => files.duplicate(small(fd), 0.., false).map(|fd| fd.to_string()),
            ["dup2", fd, to] => files.duplicate_to(small(fd), sake_files::Onto(small(to))).map(|()| to.to_owned()),
            ["pipe"] => files.pipe().map(|(read, write)| format!("{read} {write}")),
            ["symlink", to, path] => done(files.make_link(name(to), here(path))),
            ["readlink", path, count] => files.link_target(here(path)).map(|to| bytes(&to[..to.len().min(small(count))])),
            ["umask", mask] => Ok(files.umask(small(mask)).to_string()),
            ["fcntl", fd, command, value] => fcntl(files, small(fd), number(command), number(value)).map(|value| value.to_string()),
            ["rename", from, to] => done(files.rename(here(from), here(to), Replace::Over)),
            ["mkdir", path, mode] => done(files.make_directory(here(path), small(mode))),
            ["rmdir", path] => done(files.remove_directory(here(path))),
            ["lseek", fd, at, whence] => {
                let whence = [Whence::Start, Whence::Current, Whence::End, Whence::Hole, Whence::Data].get(usize::try_from(number(whence)).unwrap_or(usize::MAX)).copied();
                match whence {
                    Some(whence) => files.seek(small(fd), number(at), whence).map(|at| at.to_string()),
                    // (知らない数え始めは、位置を持つものだと確かめてから断る)
                    None => Err(files.seek(small(fd), 0, Whence::Current).err().unwrap_or(Failure::Refused(Refusal::Invalid))),
                }
            }
            ["truncate", path, size] => done(files.resize(here(path), number(size))),
            ["ftruncate", fd, size] => done(files.resize_open(small(fd), number(size))),
            ["stat", path] => files.stat(here(path), true).map(stat),
            ["lstat", path] => files.stat(here(path), false).map(stat),
            ["fstat", fd] => match files.stat_open(small(fd))? {
                Shown::Node(shown) => Ok(stat(shown)),
                Shown::Pipe { waiting, .. } => Ok(format!("0 mode 010660 links 0 size {waiting}")),
                Shown::Outside(number) => Ok(format!("outside {number}")),
                // (macOS の側は、ソケットを作らない)
                Shown::Socket { .. } | Shown::Anonymous => Err(Failure::Unmeasured(sake_files::Case::Outside)),
            },
            ["times", path] => files.stat(here(path), false).map(|stat| shown_times(stat.times, clock)),
            ["space", path] => files.stat(here(path), false).map(|stat| format!("0 size {} blocks {} of 4096 flags 0", stat.size, stat.held / 512)),
            ["ftimes", fd] => files.times_open(small(fd)).map(|times| shown_times(times, clock)),
            ["utimes", path, a, au, m, mu] => done(files.touch(here(path), true, touched([a, au, m, mu]))),
            ["futimes", fd, a, au, m, mu] => done(files.touch_open(small(fd), touched([a, au, m, mu]))),
            ["touch", path] => done(files.touch(here(path), true, Touch::NOW)),
            ["fsync", fd] => match files.stat_open(small(fd))? {
                Shown::Node(_) => Ok("0".to_owned()),
                Shown::Pipe { .. } => Err(Refusal::Invalid.into()),
                Shown::Outside(number) => Ok(format!("outside {number}")),
                Shown::Socket { .. } | Shown::Anonymous => Err(Failure::Unmeasured(sake_files::Case::Outside)),
            },
            ["list", fd, size] => list(files, small(fd), small(size)),
            _ => panic!("知らない操作 {words:?}"),
        }
    }

    /// 全ての列の全ての操作に macOS と同じに答え、どの操作の後でも内部の表が合っている。
    #[test]
    fn every_case_answers_as_macos_did() {
        assert_eq!(compare(&SUITES), (14_509, 0, Vec::new()));
    }

    /// ディレクトリの列挙の順・位置・終わりは macOS と同じ。ASCII でない名前の列は、比べ方を確かめていないので、そこで止める。
    #[test]
    fn every_listing_is_as_on_macos() {
        assert_eq!(compare(&[LISTS]), (247, NAMES_UNMEASURED, Vec::new()));
    }

    /// 四つの時刻は macOS と同じ。
    #[test]
    fn every_time_is_as_on_macos() {
        assert_eq!(compare(&[TIMES]), (1730, 0, Vec::new()));
    }

    /// ファイルの取る場所は macOS と同じ。
    #[test]
    fn every_file_takes_room_as_on_macos() {
        assert_eq!(compare(&[SPACE]), (89, 0, Vec::new()));
    }

    /// 列の数と、macOS と違う答え。
    fn compare(suites: &[&str]) -> (usize, usize, Vec<String>) {
        let (mut cases, mut stopped) = (0_usize, 0_usize);
        let mut wrong = Vec::new();
        for suite in suites {
            let (mut files, mut case, mut ended, mut ticks, mut calls) = (system(room()), "", false, 0_i64, 0_u32);
            for line in suite.lines() {
                if let Some(name) = line.strip_prefix("case ") {
                    (files, case, ended, ticks, calls) = (system(room()), name, false, 0, 0);
                    cases = cases.checked_add(1).unwrap();
                    continue;
                }
                if ended {
                    continue;
                }
                let (operation, expected) = line.split_once(" = ").unwrap();
                if operation == "tick" {
                    (ticks, calls) = (ticks.saturating_add(1), 0);
                    continue;
                }
                // (本物の時計と同じに、同じ一秒の中でも呼び出しごとに進む)
                calls = calls.saturating_add(1);
                files.set_now(Time { seconds: EPOCH.saturating_add(ticks), nanos: calls });
                let words: Vec<&str> = operation.split_ascii_whitespace().collect();
                let answer = match call(&mut files, &words, EPOCH.saturating_add(ticks)) {
                    Err(Failure::Unmeasured(sake_files::Case::NameBytes)) => {
                        (ended, stopped) = (true, stopped.saturating_add(1));
                        continue;
                    }
                    Ok(answer) => answer,
                    Err(Failure::Refused(refusal)) => format!("errno {}", errno(refusal)),
                    // (知らない fcntl の命令は、置き場所が ENOTTY で断る。番号は OS の層が持つ)
                    Err(Failure::Unmeasured(sake_files::Case::Outside)) if words[0] == "fcntl" => "errno 25".to_owned(),
                    Err(other) => format!("{other:?}"),
                };
                if answer != expected {
                    wrong.push(format!("{case}: {operation}: {answer} (macOS は {expected})"));
                }
                if let Err(broken) = files.audit() {
                    panic!("{case}: {operation} の後: {broken:?}");
                }
            }
        }
        wrong.truncate(20);
        (cases, stopped, wrong)
    }

    #[test]
    fn a_directory_is_entered_through_its_descriptor() {
        let mut files = system(room());
        files.make_directory(Path::here(b"a"), 0o755).unwrap();
        let fd = open(&mut files, "a", 0x10_0000, 0).unwrap();
        files.enter_open(fd).unwrap();
        files.make_directory(Path::here(b"b"), 0o755).unwrap();
        assert!(files.stat(Path::here(b"/a/b"), false).is_ok());
        // 開いてあるディレクトリからの名前。`/` で始まれば根から
        assert!(files.stat(Path { from: From::Open(fd), name: b"b" }, false).is_ok());
        assert!(files.stat(Path { from: From::Open(60), name: b"/a" }, false).is_ok());
        assert_eq!(files.stat(Path { from: From::Open(60), name: b"a" }, false), Err(Refusal::BadDescriptor.into()));
        files.audit().unwrap();
    }

    #[test]
    fn contents_are_kept_as_written() {
        let mut store = InMemory::new(8192);
        store.create(1).unwrap();
        store.write(1, 2, b"abc").unwrap();
        let mut out = [9; 8];
        assert_eq!(store.read(1, 1, &mut out), Ok(4));
        assert_eq!(&out, b"\0abc\x09\x09\x09\x09");
        assert_eq!(store.read(1, 5, &mut out), Ok(0));
        store.resize(1, 3).unwrap();
        store.resize(1, 4).unwrap();
        assert_eq!((store.read(1, 0, &mut out), &out[..4], store.size(1)), (Ok(4), b"\0\0a\0".as_slice(), Ok(4)));
        store.create(2).unwrap();
        assert_eq!(store.write(2, 4095, b"12"), Err(StoreError::Full));
        assert_eq!(store.size(2), Ok(0));
        store.write(2, 4094, b"12").unwrap();
        assert_eq!(store.count(), 2);
        store.remove(1).unwrap();
        assert_eq!((store.count(), store.size(1), store.remove(1)), (1, Err(StoreError::Failed), Err(StoreError::Failed)));
        store.write(2, 4096, b"7890").unwrap();
        let mut out = [9; 5];
        assert_eq!((store.read(2, 4095, &mut out), &out), (Ok(5), b"27890"));
    }

    /// 書いたことの無い所は場所を取らず、置いてある所と隙間の境目を探せる。
    #[test]
    fn gaps_take_no_room() {
        let mut store = InMemory::new(8192);
        store.create(1).unwrap();
        store.write(1, 1 << 40, b"abc").unwrap();
        store.write(1, 10, b"d").unwrap();
        assert_eq!((store.held(1), store.size(1)), (Ok(8192), Ok((1 << 40) + 3)));
        let find = |at, side| store.next(1, at, side).unwrap();
        assert_eq!([0, 4095, 4096, 1 << 40, (1 << 40) + 3].map(|at| find(at, Side::Data)), [Some(0), Some(4095), Some(1 << 40), Some(1 << 40), None]);
        assert_eq!([0, 4095, 4096, 5000, 1 << 40].map(|at| find(at, Side::Gap)), [Some(4096), Some(4096), Some(4096), Some(5000), None]);
        store.resize(1, 11).unwrap();
        store.resize(1, 10).unwrap();
        store.resize(1, 20).unwrap();
        let mut out = [9; 12];
        assert_eq!((store.read(1, 8, &mut out), out, store.held(1)), (Ok(12), [0; 12], Ok(4096)));
        store.resize(1, 0).unwrap();
        assert_eq!(store.held(1), Ok(0));
    }

    /// 内容への操作。
    #[derive(Clone, Copy, Debug)]
    enum Change {
        Write(u64, u64),
        Resize(u64),
        Reserve(u64, u64, bool),
        Punch(u64, u64),
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        /// 塊ごとの状態 (無い・取っておいた・置いてある) を並べた模型と比べる。
        #[test]
        fn reserved_and_punched_contents_match_a_model(changes in proptest::collection::vec(change(), 0..24)) {
            let mut store = InMemory::new(1 << 20);
            store.create(1).unwrap();
            let (mut bytes, mut pages, mut size) = (vec![0_u8; 0x8000], [None::<bool>; 8], 0_usize);
            let page = |at: u64| usize::try_from(at / 4096).unwrap();
            for change in changes {
                match change {
                    Change::Write(at, length) => {
                        store.write(1, at, &vec![7; usize::try_from(length).unwrap()]).unwrap();
                        let (at, end) = (usize::try_from(at).unwrap(), usize::try_from(at.saturating_add(length)).unwrap());
                        if end > at {
                            bytes[at..end].fill(7);
                            pages[at / 4096..end.div_ceil(4096)].fill(Some(true));
                            size = size.max(end);
                        }
                    }
                    Change::Resize(to) => {
                        store.resize(1, to).unwrap();
                        let to = usize::try_from(to).unwrap();
                        if to <= size {
                            bytes[to..].fill(0);
                            pages[to.div_ceil(4096)..].fill(None);
                        }
                        size = to;
                    }
                    Change::Reserve(at, end, grow) => {
                        store.reserve(1, at, end, grow).unwrap();
                        if end > at {
                            for held in &mut pages[page(at)..=page(end.saturating_sub(1))] {
                                *held = Some(held.is_some());
                            }
                            if grow {
                                size = size.max(usize::try_from(end).unwrap());
                            }
                        }
                    }
                    Change::Punch(at, end) => {
                        store.punch(1, at, end).unwrap();
                        if end > at {
                            bytes[usize::try_from(at).unwrap()..usize::try_from(end).unwrap()].fill(0);
                            for held in pages.iter_mut().take(page(end)).skip(page(at.saturating_add(4095))) {
                                *held = None;
                            }
                        }
                    }
                }
                let mut out = vec![9; 0x8000];
                prop_assert_eq!(store.read(1, 0, &mut out), Ok(size));
                prop_assert_eq!(&out[..size], &bytes[..size]);
                prop_assert_eq!(store.size(1), Ok(u64::try_from(size).unwrap()));
                let held = u64::try_from(pages.iter().flatten().count()).unwrap().saturating_mul(4096);
                prop_assert_eq!(store.held(1), Ok(held));
                let first = |data: bool| (0..size.div_ceil(4096)).find(|index| (pages[*index] == Some(true)) == data).map(|index| u64::try_from(index).unwrap().saturating_mul(4096));
                prop_assert_eq!(store.next(1, 0, Side::Data), Ok(first(true)));
                prop_assert_eq!(store.next(1, 0, Side::Gap), Ok(first(false)));
            }
        }
    }

    fn change() -> impl Strategy<Value = Change> {
        let at = || prop_oneof![0..0x7000_u64, (0..7_u64).prop_map(|page| page.saturating_mul(4096))];
        let range = move || (at(), at()).prop_map(|(a, b)| (a.min(b), a.max(b)));
        prop_oneof![
            (at(), 0..0x1000_u64).prop_map(|(at, length)| Change::Write(at, length)),
            at().prop_map(Change::Resize),
            (range(), any::<bool>()).prop_map(|((at, end), grow)| Change::Reserve(at, end, grow)),
            range().prop_map(|(at, end)| Change::Punch(at, end)),
        ]
    }

    /// 内容は、書くだけの記述子からも、閉じた後も、名前だけで見える。無くなれば空。
    #[test]
    fn a_file_shows_its_contents_without_a_descriptor() {
        let mut files = system(room());
        let fd = open(&mut files, "a", 0x201, 0o644).unwrap();
        files.write(fd, b"hello").unwrap();
        let file = files.file(fd).unwrap().unwrap();
        files.close(fd).unwrap();
        let mut out = [9; 4];
        assert_eq!((files.length(file), files.contents(file, 2, &mut out)), (Ok(5), Ok(3)));
        assert_eq!(&out, b"llo\x09");
        assert_eq!(files.contents(file, 5, &mut out), Ok(0));
        files.unlink(Path::here(b"a")).unwrap();
        assert_eq!((files.length(file), files.contents(file, 0, &mut out)), (Ok(0), Ok(0)));
        // 普通のファイルでないもの
        files.make_directory(Path::here(b"b"), 0o755).unwrap();
        let directory = open(&mut files, "b", 0, 0).unwrap();
        let (read, _) = files.pipe().unwrap();
        assert_eq!((files.file(directory), files.file(read), files.file(40)), (Ok(None), Ok(None), Err(Refusal::BadDescriptor.into())));
        files.attach(50, 7, Access::Read).unwrap();
        assert_eq!(files.file(50), Err(Failure::Unmeasured(Case::Outside)));
    }

    /// `contents` を書いたファイル `a` と、その記述子と見張り。
    fn watching(contents: &[u8]) -> (Files<InMemory>, i32, Watched) {
        let mut files = system(room());
        let fd = open(&mut files, "a", 0x202, 0o644).unwrap();
        files.write(fd, contents).unwrap();
        let file = files.file(fd).unwrap().unwrap();
        let watched = files.watch(file).unwrap();
        (files, fd, watched)
    }

    /// 見張る者の写しは、知らされた所だけを読み直せば、どの操作の後もファイルと同じ。名前と記述子が無くなっても内容は残る。
    #[test]
    fn changes_reach_the_watcher() {
        let (mut files, fd, watched) = watching(b"hello");
        let file = watched.file();
        assert_eq!(files.file(fd), Ok(Some(file)));
        let before = files.clone();
        assert_eq!(files.watch(file), Err(Failure::Broken("見張れないファイル")));
        assert_eq!((&files, files.audit()), (&before, Ok(())));
        assert_eq!(files.changes(&watched), None);
        // 上から書く、二か所に書く、隙間を空けて伸ばす、縮める、長さだけ伸ばす
        files.write_at(fd, b"EL", 1).unwrap();
        assert_eq!((files.changes(&watched), files.changes(&watched)), (Some(1..3), None));
        files.write_at(fd, b"o", 4).unwrap();
        files.write_at(fd, b"h", 0).unwrap();
        files.write_at(fd, b"", 100).unwrap();
        assert_eq!(files.changes(&watched), Some(0..5));
        files.resize_open(fd, 5).unwrap();
        assert_eq!(files.changes(&watched), None);
        files.write_at(fd, b"!", 9).unwrap();
        assert_eq!(files.changes(&watched), Some(5..10));
        files.resize_open(fd, 3).unwrap();
        assert_eq!(files.changes(&watched), Some(3..10));
        files.resize(Path::here(b"a"), 6).unwrap();
        assert_eq!(files.changes(&watched), Some(3..6));
        // 自分の書き戻したものは知らされない
        files.put_back(&watched, 4, b"xy\0").unwrap();
        assert_eq!(files.put_back(&watched, 7, b"no"), Err(Failure::Broken("ファイルの終わりより先の頁を戻す")));
        let mut out = [9; 8];
        assert_eq!((files.contents(file, 0, &mut out), &out), (Ok(6), b"hEL\0xy\x09\x09"));
        assert_eq!(files.changes(&watched), None);
        // 開いて捨てるのも、名前と記述子が無くなった後の内容も同じ
        files.close(fd).unwrap();
        let fd = open(&mut files, "a", 0x401, 0).unwrap();
        assert_eq!(files.changes(&watched), Some(0..6));
        files.write(fd, b"last").unwrap();
        files.close(fd).unwrap();
        files.unlink(Path::here(b"a")).unwrap();
        assert_eq!((files.length(file), files.changes(&watched), files.audit()), (Ok(4), Some(0..4), Ok(())));
        files.unwatch(watched).unwrap();
        assert_eq!((files.length(file), files.audit()), (Ok(0), Ok(())));
        assert_eq!(files.watch(file), Err(Failure::Broken("見張れないファイル")));
    }

    /// 写しがファイルの終わりより先に書いたものは、ファイルには無いが写しには見え、書き込みが伸ばせば内容になり、長さを変えれば消える。
    #[test]
    fn what_is_past_the_end_stays_in_the_page() {
        let (mut files, fd, watched) = watching(b"ab");
        let file = watched.file();
        // 写しに見えるもの、ファイルの内容、変わった所
        let seen = |files: &mut Files<InMemory>, from: u64| {
            let (mut shown, mut read) = ([0; 9], [0; 9]);
            let shown = files.contents(file, from, &mut shown).map(|count| shown[..count].to_vec()).unwrap();
            let read = files.read_at(fd, &mut read, 0).map(|count| read[..count].to_vec()).unwrap();
            (String::from_utf8(shown).unwrap(), String::from_utf8(read).unwrap(), files.changes(&watched))
        };
        let is = |shown: &str, read: &str, changes| (shown.to_owned(), read.to_owned(), changes);
        assert_eq!(files.put_back(&watched, 0, b"ABcdefg"), Ok(()));
        assert_eq!(seen(&mut files, 0), is("ABcdefg", "AB", None));
        assert_eq!((seen(&mut files, 4), seen(&mut files, 7), seen(&mut files, 9)), (is("efg", "AB", None), is("", "AB", None), is("", "AB", None)));
        // 伸びない書き込みは尾に触れない。二つ先への書き込みは、間の尾を内容にし、残りは尾のまま
        for (data, at, shown, read, changed) in [("b", 1, "Abcdefg", "Ab", 1..2), ("E", 4, "AbcdEfg", "AbcdE", 2..5), ("F", 5, "AbcdEFg", "AbcdEF", 5..6), ("!", 8, "AbcdEFg\0!", "AbcdEFg\0!", 6..9)] {
            files.write_at(fd, data.as_bytes(), at).unwrap();
            assert_eq!(seen(&mut files, 0), is(shown, read, Some(changed)));
        }
        // 長さを変えれば消える。同じ長さなら残る。0 に書き直しても消える
        files.resize_open(fd, 2).unwrap();
        files.put_back(&watched, 0, b"ABcd").unwrap();
        files.changes(&watched).unwrap();
        files.resize_open(fd, 2).unwrap();
        assert_eq!(seen(&mut files, 0), is("ABcd", "AB", None));
        files.resize_open(fd, 1).unwrap();
        assert_eq!(seen(&mut files, 0), is("A", "A", Some(1..4)));
        files.put_back(&watched, 0, b"Ab").unwrap();
        files.resize_open(fd, 3).unwrap();
        assert_eq!(seen(&mut files, 0), is("A\0\0", "A\0\0", Some(1..3)));
        files.put_back(&watched, 0, b"123x").unwrap();
        files.put_back(&watched, 0, b"123\0").unwrap();
        assert_eq!(seen(&mut files, 0), is("123", "123", None));
        // 見張り終えても、ファイルが在る間は残る
        files.put_back(&watched, 0, b"123x").unwrap();
        files.unwatch(watched).unwrap();
        let mut out = [0; 9];
        assert_eq!((files.contents(file, 0, &mut out), &out[..4]), (Ok(4), &b"123x"[..]));
    }

    /// 名前も使うものも無くなった内容は残らない。
    #[test]
    fn nothing_is_left_behind() {
        let mut files = system(room());
        for round in 0..100 {
            let fd = open(&mut files, "a", 0x202, 0o644).unwrap();
            files.write(fd, &vec![1; 200_000]).unwrap_or_else(|failure| panic!("{round}: {failure:?}"));
            files.unlink(Path::here(b"a")).unwrap();
            files.close(fd).unwrap();
        }
        files.audit().unwrap();
    }

    /// 乱数の操作一つ。
    fn operation() -> impl Strategy<Value = Vec<String>> {
        let path = prop::sample::select(vec!["a", "A", "b", "a/b", "a/b/c", "b/a", ".", "..", "a/..", "a/", "/", "/a", "b/."]).prop_map(str::to_owned);
        let fd = (2..8).prop_map(|fd: i32| fd.to_string());
        let one = prop::sample::select(vec!["unlink", "rmdir", "chdir"]);
        let two = prop::sample::select(vec!["rename", "link", "symlink"]);
        let owned = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>();
        prop_oneof![
            (one, path.clone()).prop_map(move |(name, path)| owned(&[name, &path])),
            (two, path.clone(), path.clone()).prop_map(move |(name, from, to)| owned(&[name, &from, &to])),
            path.clone().prop_map(move |path| owned(&["mkdir", &path, "0755"])),
            (path, prop::sample::select(vec!["0x0", "0x202", "0x20a", "0x602"])).prop_map(move |(path, flags)| owned(&["open", &path, flags, "0644"])),
            (fd.clone(), prop::sample::select(vec!["close", "dup"])).prop_map(move |(fd, name)| owned(&[name, &fd])),
            (fd.clone(), fd.clone()).prop_map(move |(fd, to)| owned(&["dup2", &fd, &to])),
            fd.clone().prop_map(move |fd| owned(&["write", &fd, "hello"])),
            fd.prop_map(move |fd| owned(&["read", &fd, "4"])),
            Just(owned(&["pipe"])),
        ]
    }

    /// 決めた回数だけ働き、その後は全て断る置き場所。
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Failing {
        inner: InMemory,
        left: usize,
    }

    impl Failing {
        fn turn(&mut self) -> Result<&mut InMemory, StoreError> {
            self.left = self.left.checked_sub(1).ok_or(StoreError::Failed)?;
            Ok(&mut self.inner)
        }
    }

    impl Store for Failing {
        fn create(&mut self, file: u64) -> Result<(), StoreError> {
            self.turn()?.create(file)
        }
        fn size(&self, file: u64) -> Result<u64, StoreError> {
            self.inner.size(file)
        }
        fn read(&mut self, file: u64, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
            self.turn()?.read(file, at, out)
        }
        fn write(&mut self, file: u64, at: u64, data: &[u8]) -> Result<(), StoreError> {
            self.turn()?.write(file, at, data)
        }
        fn resize(&mut self, file: u64, size: u64) -> Result<(), StoreError> {
            self.turn()?.resize(file, size)
        }
        fn reserve(&mut self, file: u64, at: u64, end: u64, grow: bool) -> Result<(), StoreError> {
            self.turn()?.reserve(file, at, end, grow)
        }
        fn punch(&mut self, file: u64, at: u64, end: u64) -> Result<(), StoreError> {
            self.turn()?.punch(file, at, end)
        }
        fn held(&self, file: u64) -> Result<u64, StoreError> {
            self.inner.held(file)
        }
        fn next(&self, file: u64, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
            self.inner.next(file, at, side)
        }
        fn space(&self) -> Space {
            self.inner.space()
        }
        fn remove(&mut self, file: u64) -> Result<(), StoreError> {
            self.turn()?.remove(file)
        }
    }

    /// 断った操作は、本物の列のどこでも、何も変えていない。
    #[test]
    fn a_refused_call_changes_nothing() {
        let mut refused = 0;
        for suite in SUITES {
            let mut files = system(room());
            for line in suite.lines() {
                if line.starts_with("case ") {
                    files = system(room());
                    continue;
                }
                let words: Vec<&str> = line.split_once(" = ").unwrap().0.split_ascii_whitespace().collect();
                let before = files.clone();
                let Err(error) = call(&mut files, &words, EPOCH) else { continue };
                // (空でないと断る rmdir は、調べるのに読んでいる)
                if !(words[0] == "rmdir" && error == Refusal::NotEmpty.into()) {
                    refused += 1;
                    assert!(files == before, "{words:?}: {before:#?} から {files:#?}");
                }
            }
        }
        assert!(refused > 10_000, "{refused}");
    }

    proptest! {
        /// 置き場所がどこで失敗しても、内部の表は合っている。
        #[test]
        fn a_failed_store_leaves_the_tables_whole(left in 0..12_usize, operations in prop::collection::vec(operation(), 0..60)) {
            let mut files = system(Failing { inner: room(), left });
            for words in operations {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let answer = call(&mut files, &words, EPOCH);
                prop_assert!(!matches!(answer, Err(Failure::Broken(_))), "{:?}: {:?}", words, answer);
                prop_assert_eq!(files.audit(), Ok(()), "{:?}", words);
                for path in ["a", "b", "a/b", "b/a"] {
                    prop_assert_ne!(files.stat(here(path), true), Err(Refusal::Io.into()), "{:?} の後の {}: 内容が無い", words, path);
                }
            }
        }

        /// どんな操作の列の後でも、内部の表が合っている。
        #[test]
        fn the_tables_agree_after_any_operations(operations in prop::collection::vec(operation(), 0..60)) {
            let mut files = system(room());
            for words in operations {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                if let Err(Failure::Broken(what)) = call(&mut files, &words, EPOCH) {
                    return Err(TestCaseError::fail(format!("{words:?}: {what}")));
                }
                prop_assert_eq!(files.audit(), Ok(()), "{:?}", words);
            }
        }

        /// プロセスを増やし、替え、終え、プログラムを入れ替える間に、置き場所がどこで失敗しても、内部の表は合っている。
        #[test]
        fn a_failed_program_leaves_the_tables_whole(left in 0..60_usize, turns in prop::collection::vec((operation(), prop::option::of(prop::sample::select(vec!["a", "b", "a/b", "/bin/a", "/proc/self/exe", "/proc/3/exe"])), prop::option::of((0..4_u8, 2..6_u32))), 0..60)) {
            let mut files = system(Failing { inner: room(), left });
            let ready = files.show_processes(USER).and_then(|()| files.install(b"/bin/a", USER, b"hello")).and_then(|()| files.settle(b"/home/a", USER, USER, 0o755));
            prop_assert_eq!(files.audit(), Ok(()), "{:?}", ready);
            let (mut live, mut ended, mut now) = (BTreeSet::from([2]), BTreeSet::new(), 2);
            for (words, name, step) in turns.into_iter().filter(|_| ready.is_ok()) {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let changed = call(&mut files, &words, EPOCH).map(|_| ());
                let run = name.map_or(Ok(()), |name| {
                    let program = files.executable(here(name), LastLink::Follow)?;
                    files.code(&program)?;
                    files.run(program.clone())?;
                    if files.program() == Some(program) { Ok(()) } else { Err(Failure::Broken("動いているプログラムが違う")) }
                });
                let moved = match step {
                    Some((0, child)) if !live.contains(&child) && !ended.contains(&child) => {
                        live.insert(child);
                        files.fork(Process(child)).and_then(|()| files.reveal(Process(child), USER))
                    }
                    Some((1, next)) if live.contains(&next) => {
                        now = next;
                        files.switch(Process(next))
                    }
                    Some((2, next)) if live.contains(&next) && next != now => {
                        let moved = files.exit(Process(next));
                        // (閉じる途中で失敗すれば、まだ終わっていない)
                        if moved.is_err() {
                            prop_assert_eq!(files.audit(), Ok(()));
                            return Ok(());
                        }
                        live.remove(&now);
                        ended.insert(now);
                        now = next;
                        moved
                    }
                    Some((3, gone)) if ended.remove(&gone) => files.forget(Process(gone)),
                    Some(_) | None => Ok(()),
                };
                prop_assert!([&changed, &run, &moved].iter().all(|answer| !matches!(answer, Err(Failure::Broken(_)))), "{:?} {:?} {:?}: {:?} {:?} {:?}", words, name, step, changed, run, moved);
                prop_assert_eq!(files.audit(), Ok(()), "{:?} {:?} {:?}", words, name, step);
            }
        }
    }

    /// 子は開いたものの位置とパイプを親と分け合い、番号・居る所・umask・プログラムは分け合わない。
    #[test]
    fn processes_share_what_was_open() {
        let (parent, child) = (Process(2), Process(3));
        let mut files = system(room());
        files.show_processes(USER).unwrap();
        files.install(b"/bin/a", USER, b"hello").unwrap();
        files.settle(b"/home/a", USER, USER, 0o755).unwrap();
        files.make_directory(here("d"), 0o755).unwrap();
        let fd = open(&mut files, "f", 0x202, 0o644).unwrap();
        files.write(fd, b"0123456789").unwrap();
        files.seek(fd, 0, Whence::Start).unwrap();
        let (read, write) = files.pipe().unwrap();
        files.fork(child).unwrap();
        files.reveal(child, USER).unwrap();
        // 居ないプロセスへは替えられず、何も変わらない。居る番号は増やせず、除けない。
        let before = files.clone();
        assert!(matches!(files.switch(Process(9)), Err(Failure::Broken(_))) && matches!(files.fork(child), Err(Failure::Broken(_))) && matches!(files.forget(child), Err(Failure::Broken(_))));
        assert_eq!(files, before);

        files.switch(child).unwrap();
        let mut four = [0; 4];
        assert_eq!((files.read(fd, &mut four), four), (Ok(4), *b"0123"));
        files.close(read).unwrap();
        files.enter(here("d")).unwrap();
        files.umask(0o077);
        files.write(write, b"xy").unwrap();
        let link = |files: &mut Files<InMemory>, name: &str| files.link_target(here(name)).map(std::borrow::Cow::into_owned);
        assert_eq!([link(&mut files, "/proc/self"), link(&mut files, "/proc/3/exe")], [Ok(b"3".to_vec()), Ok(b"/bin/a".to_vec())]);
        files.switch(parent).unwrap();
        assert_eq!(link(&mut files, "/proc/self"), Ok(b"2".to_vec()));
        assert_eq!((files.read(fd, &mut four), four), (Ok(4), *b"4567"));
        assert_eq!((files.umask(0o022), files.stat(here("f"), true).map(|stat| stat.size)), (0o022, Ok(10)));

        // 書く側は、子が終わるまで開いている。
        files.close(write).unwrap();
        assert_eq!((files.read(read, &mut four), &four[..2]), (Ok(2), &b"xy"[..]));
        assert_eq!(files.read(read, &mut four), Err(Refusal::WouldBlock.into()));
        files.switch(child).unwrap();
        files.exit(parent).unwrap();
        assert_eq!(files.read(read, &mut four), Ok(0));
        assert_eq!(link(&mut files, "/proc/3/exe"), Err(Refusal::NoEntry.into()));
        files.forget(child).unwrap();
        assert!(matches!(files.forget(child), Err(Failure::Broken(_))));
        files.audit().unwrap();
    }
}
