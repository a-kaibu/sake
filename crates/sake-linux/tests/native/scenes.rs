//! guest/linux/process.c の場面を、i386 と x86-64 の両方で本物の Linux と比べる。場面の一覧はここの二つだけで、足した場面は両方に当たる。

use sake_testkit::linux::{self, x64 as guests};

use super::place;

/// process.c の場面は本物の port・ファイル・SysV の鍵を使うので、i386 と x86-64 の照合は同時に走らせない。
static SCENES_ON_LINUX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 一つ目の組の場面 (guest/linux/process.c)。i386 と x86-64 の両方で本物と比べる。
const FIRST_SCENES: [&str; 15] = ["basic", "memory", "files", "tree", "many", "spin", "killed", "ids", "orphan", "held", "vfork", "piped", "broken", "sleepers", "timed"];

/// 特権の利用者では比べない場面。場面を足したら i386 と x86-64 の両方で本物と比べる。
const SCENES: [&str; 77] = ["processes", "process_counts", "stats", "volumes", "machine", "reports", "priorities", "schedules", "clock_adjustments", "io_priorities", "personas", "attributes", "advices", "memories", "events", "socket_events", "inet_events", "maps", "paths", "mount_table", "absent", "statistics", "clones", "waits", "flushes", "locks", "allocations", "owners", "fifos", "stops", "places", "titles", "descriptors", "devlinks", "reports_on", "sockets", "pairs", "nodes", "naming", "listening", "messages", "datagrams", "envelopes", "internet", "internet_talk", "internet_waiting", "internet_reuse", "internet_udp", "internet_table", "internet_names", "networks", "privileged", "device_commands", "terminals", "terminal_jobs", "message_queues", "semaphores", "segments", "inotify", "listings", "rights", "peer_credentials", "shared_volume", "file_locks", "record_locks", "timed_polls", "resource_limits", "stack_limit", "tcp_options", "pidfds", "file_size_limit", "memory_limit", "unnamed_files", "shared_files", "system_files", "route_tables", "interface_requests"];

#[test]
fn processes_behave_like_linux() {
    let _alone = SCENES_ON_LINUX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let process = place(linux::PROCESS).unwrap();
    for scene in FIRST_SCENES.into_iter().chain(["old"]) {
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
        for scene in SCENES {
            process.compare(&[scene], &[]).unwrap();
        }
    }
}

/// process.c の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_processes_behave_like_linux() {
    let _alone = SCENES_ON_LINUX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let process = place(guests::PROCESS).unwrap();
    let superuser = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) == 0;
    let mut failed = Vec::new();
    let mut scenes: Vec<&[&str]> = Vec::new();
    for scene in &FIRST_SCENES {
        scenes.push(std::slice::from_ref(scene));
    }
    if !superuser {
        for scene in ["exec", "borrowed"].iter().chain(&SCENES) {
            scenes.push(std::slice::from_ref(scene));
        }
        scenes.push(&["arguments", "one", "two words", ""]);
    }
    scenes.push(&["fed"]);
    for arguments in scenes {
        let input: &[u8] = if arguments == ["fed"] { b"abcde" } else { b"" };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| process.compare64(arguments, input).map(drop))) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => failed.push(format!("{arguments:?}: {error}")),
            Err(_) => failed.push(format!("{arguments:?}")),
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
