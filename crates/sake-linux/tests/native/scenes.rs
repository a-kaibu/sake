//! guest/linux/process.c の場面を、i386 と x86-64 の両方で本物の Linux と比べる。場面の一覧はここの二つだけで、足した場面は両方に当たる。

use sake_testkit::linux::{self, x64 as guests};

use super::{Tried, place};

/// process.c の場面は本物の port・ファイル・SysV の鍵を使うので、i386 と x86-64 の照合は同時に走らせない。
static SCENES_ON_LINUX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 一つ目の組の場面 (guest/linux/process.c)。i386 と x86-64 の両方で本物と比べる。
const FIRST_SCENES: [&str; 15] = ["basic", "memory", "files", "tree", "many", "spin", "killed", "ids", "orphan", "held", "vfork", "piped", "broken", "sleepers", "timed"];

/// 特権の利用者では比べない場面。場面を足したら i386 と x86-64 の両方で本物と比べる。
const SCENES: [&str; 81] = ["processes", "process_counts", "stats", "volumes", "machine", "reports", "priorities", "schedules", "clock_adjustments", "io_priorities", "personas", "attributes", "advices", "memories", "memory_names", "fork_advices", "protection_keys", "events", "socket_events", "inet_events", "maps", "paths", "mount_table", "absent", "statistics", "clones", "waits", "flushes", "locks", "allocations", "owners", "fifos", "stops", "places", "titles", "descriptors", "devlinks", "reports_on", "sockets", "pairs", "nodes", "naming", "listening", "messages", "datagrams", "envelopes", "internet", "internet_talk", "internet_waiting", "internet_reuse", "internet_balance", "internet_udp", "internet_table", "internet_names", "networks", "privileged", "device_commands", "terminals", "terminal_jobs", "message_queues", "semaphores", "segments", "inotify", "listings", "rights", "peer_credentials", "shared_volume", "file_locks", "record_locks", "timed_polls", "resource_limits", "stack_limit", "tcp_options", "pidfds", "file_size_limit", "memory_limit", "unnamed_files", "shared_files", "system_files", "route_tables", "interface_requests"];

/// 一つの場面の呼び方と入力。
#[derive(Clone, Copy)]
struct Call {
    arguments: &'static [&'static str],
    input: &'static [u8],
}

/// 同時に走らせてよい場面の組。組の中は一覧の順に一つずつ走らせる。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    /// 本物の port を使う場面。
    Ports,
    /// 名前の付いた物 (ファイル・SysV の鍵・port) を使わず、待ちの長い場面。
    Nameless,
    /// その他の場面。ファイルや鍵の名前を分け合うので、一つずつ走らせる。
    Shared,
}

fn lane(arguments: &[&str]) -> Lane {
    match arguments {
        [name] if name.starts_with("internet") => Lane::Ports,
        ["held" | "orphan" | "spin" | "stack_limit"] => Lane::Nameless,
        _ => Lane::Shared,
    }
}

/// 特権の利用者で動かしているか。
fn superuser() -> Tried<bool> {
    Ok(std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self")?) == 0)
}

/// 比べる場面の呼び方の全て。特権の利用者の execve は、sake が本物の答えを確かめていない使い方として止まる。
fn calls() -> Tried<Vec<Call>> {
    let plain = |arguments| Call { arguments, input: b"" };
    let mut calls: Vec<Call> = FIRST_SCENES.iter().map(|scene| plain(std::slice::from_ref(scene))).collect();
    if !superuser()? {
        calls.extend(["exec", "borrowed"].iter().chain(&SCENES).map(|scene| plain(std::slice::from_ref(scene))));
        calls.push(plain(&["arguments", "one", "two words", ""]));
    }
    calls.push(Call { arguments: &["fed"], input: b"abcde" });
    Ok(calls)
}

/// `calls` を組ごとの糸で比べ、違った場面を全て集めて失敗にする。
fn compare_all(calls: &[Call], compare: impl Fn(Call) -> Tried<()> + Sync) {
    let compare = &compare;
    let failed: Vec<String> = std::thread::scope(|scope| {
        let lanes = [Lane::Ports, Lane::Nameless, Lane::Shared].map(|of| {
            scope.spawn(move || {
                let mut failed = Vec::new();
                for &call in calls.iter().filter(|call| lane(call.arguments) == of) {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| compare(call))) {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => failed.push(format!("{:?}: {error}", call.arguments)),
                        Err(_) => failed.push(format!("{:?}", call.arguments)),
                    }
                }
                failed
            })
        });
        lanes.into_iter().flat_map(|lane| lane.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    });
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn processes_behave_like_linux() {
    let _alone = SCENES_ON_LINUX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let process = place(linux::PROCESS).unwrap();
    let mut calls = calls().unwrap();
    calls.push(Call { arguments: &["old"], input: b"" });
    compare_all(&calls, |call| process.compare(call.arguments, call.input).map(drop));
}

/// process.c の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_processes_behave_like_linux() {
    let _alone = SCENES_ON_LINUX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let process = place(guests::PROCESS).unwrap();
    compare_all(&calls().unwrap(), |call| process.compare64(call.arguments, call.input).map(drop));
}
