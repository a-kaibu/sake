//! 操作の一行を呼び、答えを文字にする。

use sake_files::Links;
use super::*;

pub(super) fn errno(refusal: Refusal) -> u8 {
    match refusal {
        Refusal::NotPermitted => 1,
        Refusal::NoEntry => 2,
        Refusal::Io => 5,
        Refusal::NothingThere | Refusal::NoControllingTerminal => 6,
        Refusal::BadDescriptor => 9,
        Refusal::Denied => 13,
        Refusal::Exists => 17,
        Refusal::Busy => 16,
        Refusal::ReadOnly => 30,
        Refusal::CrossDevice => 18,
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
        Refusal::FileTooLarge | Refusal::OverFileSizeLimit => 27,
        Refusal::NoSpace => 28,
        Refusal::NotSeekable => 29,
        Refusal::NoReader => 32,
        Refusal::WouldBlock => 35,
        Refusal::TooManyLinks => 62,
        Refusal::TooLong => 63,
        Refusal::IllegalSequence => 92,
        Refusal::NotEmpty => 66,
        Refusal::NotSupported => 45,
        Refusal::Overflow => 84,
        Refusal::NoData => 93,
    }
}

pub(super) const STATUS: [(u32, Status); 5] = [(4, Status::NONBLOCK), (8, Status::APPEND), (0x40, Status::ASYNC), (0x80, Status::SYNC), (0x40_0000, Status::DATA_SYNC)];

pub(super) fn status(flags: u32) -> Status {
    STATUS.iter().filter(|(bit, _)| flags & bit != 0).fold(Status::NONE, |all, (_, one)| all.with(*one))
}

pub(super) fn number(word: &str) -> i64 {
    let (digits, negative) = word.strip_prefix('-').map_or((word, false), |digits| (digits, true));
    let (digits, base) = match digits.strip_prefix("0x") {
        Some(digits) => (digits, 16),
        None if digits.len() > 1 && digits.starts_with('0') => (digits, 8),
        None => (digits, 10),
    };
    let size = i128::from(u64::from_str_radix(digits, base).unwrap());
    i64::try_from(if negative { 0_i128.saturating_sub(size) } else { size }).unwrap()
}

pub(super) fn small<T: TryFrom<i64, Error: std::fmt::Debug>>(word: &str) -> T {
    T::try_from(number(word)).unwrap()
}

pub(super) fn name(word: &str) -> &[u8] {
    if word == "''" { b"" } else { word.as_bytes() }
}

pub(super) fn here(word: &str) -> Path<'_> {
    Path::here(name(word))
}

pub(super) fn open<S: Store>(files: &mut Files<S>, path: &str, flags: u32, mode: u16) -> Answer<i32> {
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

pub(super) fn fcntl<S: Store>(files: &mut Files<S>, fd: i32, command: i64, value: i64) -> Answer<i64> {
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
            Shown::Node(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Failure::Unmeasured(sake_files::Case::Outside),
            Shown::Pipe { .. } | Shown::Outside(_) => Refusal::BadDescriptor.into(),
        }),
    }
}

pub(super) fn bytes(got: &[u8]) -> String {
    got.iter().fold(format!("{} ", got.len()), |mut shown, byte| {
        write!(shown, "{byte:02x}").unwrap();
        shown
    })
}

pub(super) fn stat(stat: Stat) -> String {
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
pub(super) fn list<S: Store>(files: &mut Files<S>, fd: i32, size: usize) -> Answer<String> {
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
        let same = match files.stat(Path { from: From::Open(fd), name: name.as_bytes() }, Links::Keep) {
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

pub(super) fn done(answer: Answer<()>) -> Answer<String> {
    answer.map(|()| "0".to_owned())
}

pub(super) fn fill(count: &str, read: impl FnOnce(&mut [u8]) -> Answer<usize>) -> Answer<String> {
    let mut out = vec![0; small::<usize>(count)];
    read(&mut out).map(|got| bytes(&out[..got]))
}

/// 時刻の書き方: この列の `tick` の番号、列より前なら `old`、時計の出しようのない時刻はそのまま。
pub(super) fn shown_times(times: Times, clock: i64) -> String {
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
pub(super) fn touched([a, au, m, mu]: [&str; 4]) -> Touch {
    let at = |seconds: &str, micros: &str| {
        let nanos = number(seconds).saturating_mul(1_000_000_000).saturating_add(number(micros).saturating_mul(1000));
        Stamp::At(Time { seconds: nanos.div_euclid(1_000_000_000), nanos: u32::try_from(nanos.rem_euclid(1_000_000_000)).unwrap() })
    };
    Touch { accessed: at(a, au), modified: at(m, mu) }
}

pub(super) fn call<S: Store>(files: &mut Files<S>, words: &[&str], clock: i64) -> Answer<String> {
    match *words {
        ["read", fd, count] => fill(count, |out| files.read(small(fd), out)),
        ["pread", fd, count, at] => fill(count, |out| files.read_at(small(fd), out, number(at))),
        ["write", fd, data] => files.write(small(fd), name(data)).map(|()| name(data).len().to_string()),
        ["pwrite", fd, data, at] => files.write_at(small(fd), name(data), number(at)).map(|()| name(data).len().to_string()),
        ["open", path, flags, mode] => open(files, path, small(flags), small(mode)).map(|fd| fd.to_string()),
        ["close", fd] => done(files.close(small(fd))),
        ["link", from, to] => done(files.link(here(from), Links::Follow, here(to))),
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
        ["stat", path] => files.stat(here(path), Links::Follow).map(stat),
        ["lstat", path] => files.stat(here(path), Links::Keep).map(stat),
        ["fstat", fd] => match files.stat_open(small(fd))? {
            Shown::Node(shown) => Ok(stat(shown)),
            Shown::Pipe { waiting, .. } => Ok(format!("0 mode 010660 links 0 size {waiting}")),
            Shown::Outside(number) => Ok(format!("outside {number}")),
            // (macOS の側は、ソケットを作らない)
            Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Err(Failure::Unmeasured(sake_files::Case::Outside)),
        },
        ["times", path] => files.stat(here(path), Links::Keep).map(|stat| shown_times(stat.times, clock)),
        ["space", path] => files.stat(here(path), Links::Keep).map(|stat| format!("0 size {} blocks {} of 4096 flags 0", stat.size, stat.held / 512)),
        ["ftimes", fd] => files.times_open(small(fd)).map(|times| shown_times(times, clock)),
        ["utimes", path, a, au, m, mu] => done(files.touch(here(path), Links::Follow, touched([a, au, m, mu]))),
        ["futimes", fd, a, au, m, mu] => done(files.touch_open(small(fd), touched([a, au, m, mu]))),
        ["touch", path] => done(files.touch(here(path), Links::Follow, Touch::NOW)),
        ["fsync", fd] => match files.stat_open(small(fd))? {
            Shown::Node(_) => Ok("0".to_owned()),
            Shown::Pipe { .. } => Err(Refusal::Invalid.into()),
            Shown::Outside(number) => Ok(format!("outside {number}")),
            Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Err(Failure::Unmeasured(sake_files::Case::Outside)),
        },
        ["list", fd, size] => list(files, small(fd), small(size)),
        _ => panic!("知らない操作 {words:?}"),
    }
}
