//! 本物の Linux と比べる形で、sake の上で動かす道具 (tests/native/main.rs と tests/files/main.rs が使う)。

use std::ffi::{CStr, CString};

use kome::Duration;
use sake_core::host::Clock as _;
use sake_files::Reading;
use sake_files::store::InMemory;
use sake_host_fake::{Behavior, FakeHost};
use sake_linux::disk::{Disk, Executable, Hosted, Stamp};
use sake_linux::end::End;
use sake_linux::input::Whole;
use sake_linux::machine::Machine;
use sake_linux::run::{Options, run};
use sake_linux::stack::{Contents, Identity};
use sake_wasm::{TargetProfile, dispatch::{Limits, Translator}};
use sake_wasmi::Wasmi;

use crate::real::{Ended, Finish, Tried};

/// 両方で比べるもの。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) end: Finish,
    pub(crate) out: String,
    pub(crate) err: Vec<u8>,
}

impl Seen {
    /// 動かした結果 `ended` の、比べるものと識別。
    pub(crate) fn of(ended: Ended) -> (Seen, Identity) {
        let Ended { end, out, err, identity } = ended;
        (Seen { end, out: String::from_utf8_lossy(&out).into_owned(), err }, identity)
    }
}

/// 一つの実行。
pub(crate) struct Start<'a> {
    pub(crate) path: &'a str,
    pub(crate) exe: &'a [u8],
    pub(crate) arguments: &'a [&'a str],
    pub(crate) environment: &'a [(&'a str, &'a str)],
    pub(crate) identity: Identity,
    pub(crate) input: &'a [u8],
    /// sake の木にも置く、実行ファイルの使うもの (名前と内容)。
    pub(crate) libraries: &'a [(&'a str, &'a [u8])],
}

/// i386 の命令を翻訳する実行器。
pub(crate) fn jit() -> Tried<sake_runner::Jit> {
    let wasmi = Wasmi::new().map_err(|failure| format!("{failure:?}"))?;
    Ok(sake_jit::Jit(Translator::new(wasmi, TargetProfile::OPTIMIZING, Limits::DEFAULT)))
}

/// 照合に使う /dev/shm の、読んだ時刻の残し方。
pub(crate) fn reading() -> Tried<Reading> {
    let mounts = std::fs::read_to_string("/proc/self/mounts")?;
    // (後の行ほど新しく付けたもので、上に重なる)
    let options = mounts.lines().rev().map(|line| line.split(' ')).find_map(|mut words| (words.nth(1) == Some("/dev/shm")).then(|| words.nth(1))).flatten();
    let options: Vec<&str> = options.ok_or("/dev/shm が無い")?.split(',').collect();
    if options.contains(&"noatime") {
        return Err("/dev/shm が読んだ時刻を残さない".into());
    }
    Ok(if options.contains(&"relatime") { Reading::Relative } else { Reading::Always })
}

/// `start` を `machine` の上で、`step_limit` 個までの命令で動かした結果。
pub(crate) fn on<M: Machine>(machine: M, start: &Start<'_>, reading: Reading, step_limit: u64) -> Tried<Seen> {
    sliced(machine, start, reading, step_limit, Options::default().slice)
}

/// [`on`] を、`slice` 命令ごとに順番を替えて動かす。
pub(crate) fn sliced<M: Machine>(machine: M, start: &Start<'_>, reading: Reading, step_limit: u64, slice: u64) -> Tried<Seen> {
    let path = CString::new(start.path)?;
    let arguments: Vec<CString> = start.arguments.iter().map(|text| CString::new(*text)).collect::<Result<_, _>>()?;
    let mut words: Vec<&CStr> = vec![&path];
    words.extend(arguments.iter().map(CString::as_c_str));
    let environment: Vec<CString> = start.environment.iter().map(|(name, value)| CString::new(format!("{name}={value}"))).collect::<Result<_, _>>()?;
    let environment: Vec<&CStr> = environment.iter().map(CString::as_c_str).collect();
    let contents = Contents { path: &path, arguments: &words, environment: &environment, identity: start.identity };
    // この機械の、置ける最も低い番地。
    let lowest = std::fs::read_to_string("/proc/sys/vm/mmap_min_addr")?.trim().parse().map(Some)?;
    let mut host = FakeHost::new(Behavior { step_cost: Duration::from_nanos(10), ..Behavior::default() });
    let mut disk = Disk::new(start.identity, 0o700, reading, InMemory::new(1 << 28), host.wall(), Executable { name: &path, contents: start.exe }).map_err(|failure| format!("{failure:?}"))?;
    for (name, contents) in start.libraries {
        disk.host_put(name.as_bytes(), Hosted::Program(contents, Stamp::Now)).map_err(|failure| format!("{failure:?}"))?;
    }
    let outcome = run(&mut host, &mut Whole(start.input), &mut disk, machine, contents, Options { lowest, step_limit, slice, ..Options::default() });
    let end = match outcome.end {
        End::Exited(code) => Finish::Exited(i32::from(code)),
        End::Signaled(signal) => Finish::Signaled(i32::from(signal.number())),
        other @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => Finish::Other(format!("{other:?}")),
    };
    Ok(Seen { end, out: String::from_utf8_lossy(host.stdout()).into_owned(), err: host.stderr().to_vec() })
}
