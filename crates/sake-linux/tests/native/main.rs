//! 本物の Linux との照合: 同じ実行ファイルを、この機械の Linux (番地の無作為化を切った 32 ビットのプロセス) と sake の両方で動かし、
//! 標準出力・標準エラー・終わり方を比べる。sake は参照実行器と翻訳した実行器の両方で動かす。

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::borrow::Cow;

use sake_core::exec::{Executor, Reference};
use sake_harness::Scratch;
use sake_linux::machine::{I386, Machine};
use sake_linux::stack::Identity;
use sake_testkit::linux;

#[path = "../real/mod.rs"]
mod real;
/// 実行ファイルを同じ条件で動かす道具。
#[path = "../real/program.rs"]
mod program;
/// sake の上で動かす道具。
#[path = "../real/sake.rs"]
mod on_sake;
mod memory;
mod programs;
mod ptrace;
mod segments;
mod signals;
mod uring;
mod x86_64;

use self::on_sake::{Seen, Start, jit, on, reading, sliced};
use self::program::fixed;
use self::real::{Finish, Tried};

/// 命令の数の上限。終わらないゲストを、試験の時間切れより先に、上限で止まったと分かる形で落とす。
const STEPS: u64 = 50_000_000;

/// 環境。
const ENVIRONMENT: [(&str, &str); 2] = [("LANG", "C"), ("LONG", "とても長い値 0123456789 0123456789 0123456789")];

/// 32 ビットのプロセスとして動かす CPU の名前 (setarch)。
const CPU: &str = "i386";

/// 実行ファイルを置いた場所。
struct Placed {
    path: String,
    exe: Cow<'static, [u8]>,
    /// 実行ファイルの使うもの (名前と内容)。
    libraries: Vec<(String, Vec<u8>)>,
    _scratch: Scratch,
}

/// 0 から `count` までを混ぜた数を、一行ずつ。
fn shuffled(count: u32) -> String {
    (0..count).map(|n| (n.wrapping_mul(2_654_435_761) % 100_003).to_string()).collect::<Vec<_>>().join("\n")
}

/// `exe` を、この機械で動かせるように置く。
fn place(exe: &'static [u8]) -> Tried<Placed> {
    use std::os::unix::fs::PermissionsExt as _;
    let scratch = Scratch::new("linux")?;
    let path = scratch.path().join("guest");
    std::fs::write(&path, exe)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    let path = path.to_str().ok_or("一時ディレクトリの名前が UTF-8 でない")?.to_owned();
    Ok(Placed { path, exe: Cow::Borrowed(exe), libraries: Vec::new(), _scratch: scratch })
}

/// guest/linux/<名前>.rs を、musl と標準ライブラリを静的に結合した i386 の実行ファイルにして置く。
fn compile(name: &str) -> Tried<Placed> {
    compile_for("i686-unknown-linux-musl", name)
}

/// guest/linux/<名前>.rs を、`target` の実行ファイルにして置く。
fn compile_for(target: &str, name: &str) -> Tried<Placed> {
    let scratch = Scratch::new("linux")?;
    let path = scratch.path().join("guest");
    let exe = Cow::Owned(program::compile(target, name, &path)?);
    let path = path.to_str().ok_or("一時ディレクトリの名前が UTF-8 でない")?.to_owned();
    Ok(Placed { path, exe, libraries: Vec::new(), _scratch: scratch })
}

impl Placed {
    /// この機械の Linux で動かした結果と、そのときの識別。
    fn native(&self, arguments: &[&str], input: &[u8]) -> Tried<(Seen, Identity)> {
        self.native_as(CPU, arguments, input)
    }

    /// setarch の名乗る CPU を `cpu` にして、この機械の Linux で動かす。
    fn native_as(&self, cpu: &str, arguments: &[&str], input: &[u8]) -> Tried<(Seen, Identity)> {
        program::ended(cpu, &self.path, arguments, &ENVIRONMENT, input).map(Seen::of)
    }

    /// sake で動かした結果。
    fn sake<X: Executor>(&self, mut executor: X, identity: Identity, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        self.on(I386::new(&mut executor), identity, arguments, input)
    }

    /// CPU `machine` の sake で動かした結果。
    fn on<M: Machine>(&self, machine: M, identity: Identity, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        let libraries: Vec<(&str, &[u8])> = self.libraries.iter().map(|(name, contents)| (name.as_str(), contents.as_slice())).collect();
        on(machine, &Start { path: &self.path, exe: &self.exe, arguments, environment: &ENVIRONMENT, identity, input, libraries: &libraries }, reading()?, STEPS)
    }

    /// 三つの結果が同じことを確かめ、その結果を返す。
    fn compare(&self, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        let (wanted, identity) = self.native(arguments, input)?;
        assert_eq!(self.sake(Reference, identity, arguments, input)?, wanted, "参照実行器 {arguments:?}");
        assert_eq!(self.sake(jit()?, identity, arguments, input)?, wanted, "翻訳した実行器 {arguments:?}");
        Ok(wanted)
    }
}

#[test]
fn programs_run_under_the_same_limits_on_every_machine() {
    let limits = fixed(CPU, "/usr/bin/cat").arg("/proc/self/limits").output().unwrap();
    let limits = String::from_utf8(limits.stdout).unwrap();
    let soft = |name: &str| limits.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next());
    assert_eq!((soft("Max stack size"), soft("Max core file size"), soft("Max open files")), (Some("8388608"), Some("1"), Some("1024")));
}

#[test]
fn handlers_run_like_linux() {
    let placed = place(linux::CAUGHT).unwrap();
    for scene in ["segmentation", "arithmetic", "state", "nested", "pipe", "overflow", "broken", "ended", "interrupted", "held", "posix", "forgotten", "futex", "futex_signals", "robust"] {
        placed.compare(&[scene], &[]).unwrap();
    }
    // 特権の利用者がファイルを開くことは、sake が本物の答えを確かめていない使い方として止まる。
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        placed.compare(&["named"], &[]).unwrap();
    }
    placed.compare(&["stopped"], &[]).unwrap();
}

#[test]
fn groups_behave_like_linux() {
    let caught = place(linux::CAUGHT).unwrap();
    caught.compare(&["grouped"], &[]).unwrap();
    // 特権の利用者の execve は、sake が本物の答えを確かめていない使い方として止まる。
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        caught.compare(&["replaced"], &[]).unwrap();
        caught.compare(&["robust_executed"], &[]).unwrap();
    }
}

#[test]
fn threads_behave_like_linux() {
    let caught = place(linux::CAUGHT).unwrap();
    // 特権の利用者の execve は、sake が本物の答えを確かめていない使い方として止まる。
    let privileged = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) == 0;
    for (scene, executes) in [("threads", false), ("thread_signals", false), ("thread_ends", false), ("thread_executed", true)] {
        if !(executes && privileged) {
            caught.compare(&[scene], &[]).unwrap();
        }
    }
}

#[test]
fn event_counters_match_linux() {
    place(linux::CAUGHT).unwrap().compare(&["counters"], &[]).unwrap();
}

#[test]
fn timers_ring_like_linux() {
    place(linux::CAUGHT).unwrap().compare(&["timers"], &[]).unwrap();
}

#[test]
fn usage_is_counted_like_linux() {
    place(linux::CAUGHT).unwrap().compare(&["counted"], &[]).unwrap();
}

#[test]
fn devices_match_linux() {
    // 特権の利用者がファイルを開くことは、sake が本物の答えを確かめていない使い方として止まる。
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        place(linux::PROCESS).unwrap().compare(&["devices"], &[]).unwrap();
    }
}

/// 順番を替える命令の数。どれを選んでも、プロセスの出力は Linux と同じになる。
const SLICES: [u64; 3] = [17, 257, 4_099];

/// どこで順番が替わっても結果の変わらないことを確かめる (DST)。比べる相手は順番を替えずに動かした sake で、sake が
/// Linux と同じことは [`processes_behave_like_linux`] が確かめる。本物でもう一度動かすと、決まった port を使う場面が
/// 並んで走るもう一方と取り合い、相手の来ない accept を待ち続ける。
#[test]
fn processes_do_not_depend_on_where_the_turns_change() {
    let process = place(linux::PROCESS).unwrap();
    let mut plain: Vec<&[&str]> = vec![&["basic"], &["memory"], &["tree"], &["many"], &["killed"], &["orphan"], &["held"], &["vfork"], &["piped"], &["broken"], &["sleepers"], &["timed"]];
<<<<<<< HEAD
    plain.extend([&["exec"][..], &["borrowed"], &["processes"], &["fifos"], &["stops"], &["descriptors"], &["devlinks"], &["sockets"], &["pairs"], &["nodes"], &["naming"], &["listening"], &["messages"], &["datagrams"], &["envelopes"], &["personas"], &["io_priorities"], &["attributes"], &["advices"], &["memories"], &["events"], &["socket_events"], &["inet_events"], &["maps"], &["paths"], &["mount_table"], &["internet", "internet_talk", "internet_waiting", "internet_reuse", "internet_udp", "internet_table", "internet_names"], &["reports_on"], &["networks"], &["privileged"], &["device_commands"], &["terminals"], &["terminal_jobs"], &["message_queues"], &["semaphores"], &["segments"], &["inotify"], &["listings"], &["rights"], &["peer_credentials"], &["shared_volume"], &["file_locks"], &["record_locks"], &["timed_polls"], &["resource_limits"], &["stack_limit"], &["tcp_options"], &["pidfds"], &["file_size_limit"], &["memory_limit"], &["system_files"], &["route_tables"], &["interface_requests"], &["rings"], &["ring_times"]]);
=======
    plain.extend([&["exec"][..], &["borrowed"], &["processes"], &["fifos"], &["stops"], &["descriptors"], &["devlinks"], &["sockets"], &["pairs"], &["nodes"], &["naming"], &["listening"], &["messages"], &["datagrams"], &["envelopes"], &["personas"], &["io_priorities"], &["attributes"], &["advices"], &["memories"], &["events"], &["socket_events"], &["inet_events"], &["maps"], &["paths"], &["mount_table"], &["internet", "internet_talk", "internet_waiting", "internet_reuse", "internet_udp", "internet_table", "internet_names"], &["reports_on"], &["networks"], &["privileged"], &["device_commands"], &["terminals"], &["terminal_jobs"], &["message_queues"], &["semaphores"], &["segments"], &["inotify"], &["listings"], &["rights"], &["peer_credentials"], &["shared_volume"], &["file_locks"], &["record_locks"], &["timed_polls"], &["resource_limits"], &["stack_limit"], &["tcp_options"], &["pidfds"], &["file_size_limit"], &["memory_limit"], &["unnamed_files"], &["system_files"], &["route_tables"], &["interface_requests"], &["rings"]]);
>>>>>>> origin/main
    let mut scenes: Vec<(&[&str], &[u8])> = plain.into_iter().map(|scene| (scene, &[][..])).collect();
    scenes.push((&["fed"], b"abcde"));
    for (arguments, input) in scenes {
        agrees_across_turns(&process, arguments, input).unwrap();
    }
}

/// `guest` を引数 `arguments` で、どこで順番が替わっても、替えずに動かしたのと同じ結果になる。
fn agrees_across_turns(guest: &Placed, arguments: &[&str], input: &[u8]) -> Tried<()> {
    let identity = Identity { user: 1000, group: 1000, process: 100, parent: 99, process_group: 100, session: 99 };
    let start = Start { path: &guest.path, exe: &guest.exe, arguments, environment: &ENVIRONMENT, identity, input, libraries: &[] };
    let wanted = on(I386::new(&mut Reference), &start, reading()?, STEPS)?;
    for slice in SLICES {
        let mut reference = Reference;
        let seen = sliced(I386::new(&mut reference), &start, reading()?, STEPS, slice)?;
        assert_eq!(seen, wanted, "{arguments:?} を {slice} 命令ごとに替える");
    }
    Ok(())
}

#[test]
fn processes_behave_like_linux() {
    let process = place(linux::PROCESS).unwrap();
    for scene in ["basic", "memory", "files", "tree", "many", "spin", "killed", "ids", "orphan", "old", "held", "vfork", "piped", "broken", "sleepers", "timed"] {
        process.compare(&[scene], &[]).unwrap();
    }
    process.compare(&["fed"], b"abcde").unwrap();
    // 特権の利用者の execve は、sake が本物の答えを確かめていない使い方として止まる。
    let superuser = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) == 0;
    if !superuser {
        for scene in ["exec", "borrowed"] {
            process.compare(&[scene], &[]).unwrap();
        }
        process.compare(&["arguments", "one", "two words", ""], &[]).unwrap();
        for scene in ["processes", "stats", "volumes", "machine", "reports", "priorities", "schedules", "clock_adjustments", "io_priorities", "personas", "attributes", "advices", "memories", "events", "socket_events", "inet_events", "maps", "paths", "mount_table", "absent", "statistics", "clones", "waits", "flushes", "locks", "allocations", "owners", "fifos", "stops", "places", "titles", "descriptors", "devlinks", "reports_on", "sockets", "pairs", "nodes", "naming", "listening", "messages", "datagrams", "envelopes", "internet", "internet_talk", "internet_waiting", "internet_reuse", "internet_udp", "internet_table", "internet_names", "networks", "privileged", "device_commands", "terminals", "terminal_jobs", "message_queues", "semaphores", "segments", "inotify", "listings", "rights", "peer_credentials", "shared_volume", "file_locks", "record_locks", "timed_polls", "resource_limits", "stack_limit", "tcp_options", "pidfds", "file_size_limit", "memory_limit", "unnamed_files", "system_files", "route_tables", "interface_requests"] {
            process.compare(&[scene], &[]).unwrap();
        }
    }
}

/// `spin` の子は、何度も順番が回るだけ長く回る。短いと、順番を回さなくても親が子の終わりを受け取れて、何も確かめなくなる。
#[test]
fn the_spinning_child_outlasts_several_turns() {
    let process = place(linux::PROCESS).unwrap();
    let identity = Identity { user: 1000, group: 1000, process: 100, parent: 99, process_group: 100, session: 99 };
    let start = Start { path: &process.path, exe: &process.exe, arguments: &["spin"], environment: &ENVIRONMENT, identity, input: &[], libraries: &[] };
    // 一つの順番は 100,000 命令 (`sake_linux::run`)。十回分では終わらない。
    let cut = on(I386::new(&mut Reference), &start, reading().unwrap(), 1_000_000);
    assert!(!matches!(&cut, Ok(seen) if seen.out.contains("spun 1")), "{cut:?}");
    assert!(on(I386::new(&mut Reference), &start, reading().unwrap(), STEPS).unwrap().out.contains("spun 1"));
}

/// 特権の無いプロセスの場面 `scene` を、本物と比べずに sake だけで動かす。
fn only_on_sake(scene: &str) -> Tried<Seen> {
    place(linux::PROCESS)?.sake(Reference, Identity { user: 1000, group: 1000, process: 100, parent: 99, process_group: 100, session: 99 }, &[scene], &[])
}

/// IPv6 の無い Linux (`ipv6.disable=1`) と同じに、AF_INET6 を無いと断る。IPv6 の無い機械では本物とも比べる。
#[test]
fn a_machine_without_ipv6_refuses_the_family() {
    const WANTED: &str = "socket -97\nsocket -97\nsocket -97\nsocket -97\nsocket -97\nsocket -97\nsocket -97\nsocket -22\nsocket -22\npair -97\nunwritable -14\n";
    assert_eq!(only_on_sake("inet6").unwrap().out, WANTED);
    if !std::path::Path::new("/proc/sys/net/ipv6").exists() {
        assert_eq!(place(linux::PROCESS).unwrap().compare(&["inet6"], &[]).unwrap().out, WANTED);
    }
}

/// pivot_root は、名乗る版 6.8 の順で、名前をたどる前に権限で断る (v6.8 の `fs/namespace.c` の `may_mount`)。
#[test]
fn pivot_root_refuses_before_looking_at_names() {
    assert_eq!(only_on_sake("pivot_order").unwrap().out, "unmapped -1\nfile -1\nmissing -1\nempty -1\n");
}

/// 始めのプロセスが終われば、誰にも起こされないプロセスが残っていても、始めのプロセスの終わり方で終わる。本物では
/// 残ったプロセスがそのまま居続けるので、ホストとは比べない。
#[test]
fn what_nobody_can_wake_does_not_keep_the_run() {
    let seen = only_on_sake("left_behind").unwrap();
    assert_eq!((seen.out.as_str(), seen.end), ("done\n", Finish::Exited(0)));
}

/// C のランタイムが始めに使うシステムコールの答え。
#[test]
fn startup_calls_match_linux() {
    assert_eq!(place(linux::STARTUP).unwrap().compare(&[], &[]).unwrap().end, Finish::Exited(0));
}

/// glibc が始めに使うシステムコールの答えが、この機械の Linux の通り。
#[test]
fn runtime_calls_match_linux() {
    assert_eq!(place(linux::RUNTIME).unwrap().compare(&[], &[]).unwrap().end, Finish::Exited(0));
}

/// この機械の Linux が 6.19 より前か。
fn older_than_6_19() -> Tried<bool> {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let version = release.split(|c: char| !c.is_ascii_digit()).take(2).map(str::parse).collect::<Result<Vec<u32>, _>>()?;
    Ok(version < vec![6, 19])
}

/// 書けない並びを rseq へ届けると SIGSEGV で終わる。Linux 6.19 からは EFAULT を返すので、名乗る版と同じ動きの、それより前の Linux でだけ照合する
/// (sake の答えは tests/run.rs がどの機械でも確かめる)。
#[test]
fn an_unwritable_section_ends_like_an_older_linux() {
    if older_than_6_19().unwrap() {
        assert_eq!(place(linux::RUNTIME).unwrap().compare(&["unwritable"], &[]).unwrap().end, Finish::Signaled(11));
    }
}
