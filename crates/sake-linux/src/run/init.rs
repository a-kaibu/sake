//! 実行の外に居る番号 1 の init の、`/proc/1` の内容。プログラムを持たないので、記憶と使った時間は 0。

use sake_linux_core::stat::{self, Activity, Life, Memory, Status};
use sake_linux_core::status::{self, Report, Sizes};

use crate::calls;

/// init の番号。
pub(super) const INIT: u32 = 1;
/// init の名前 (`comm`)。
pub(super) const NAMED: &[u8] = b"init\n";
/// init の引数の並び (`cmdline`)。
pub(super) const ARGUMENTS: &[u8] = b"/sbin/init\0";
/// init の `umask`。
const MASK: u16 = 0o022;
/// 記述子の表の大きさ (Linux の表の始めの大きさ)。
const DESCRIPTORS: u32 = 64;

/// 名前の欄。
fn name() -> &'static [u8] {
    match NAMED.strip_suffix(b"\n") {
        Some(name) => name,
        None => NAMED,
    }
}

/// `/proc/1/stat` の一行。
pub(super) fn line() -> Vec<u8> {
    let life = Life::Alive(Activity::Sleeping, Memory::default());
    stat::line(&Status { process: INIT, name: name(), life, parent: 0, group: INIT, session: INIT, terminal: None, executed: true, faults: [0, 0], ticks: [0, 0], started: 0, pending: 0, blocked: 0, ignored: 0, caught: 0, nice: 0, threads: 1 })
}

/// `/proc/1/status` の内容。
pub(super) fn described() -> Vec<u8> {
    let life = status::Life::Alive { activity: status::Activity::Sleeping, umask: MASK, descriptors: DESCRIPTORS, sizes: Sizes::default(), text: 0 };
    status::status(&Report { name: name(), life, process: INIT, thread: INIT, parent: 0, tracer: 0, group: INIT, session: INIT, user: 0, user_group: 0, capable: true, named: false, queued: 0, no_new_privileges: false, seccomp: (0, 0), queue_limit: calls::SIGNAL_QUEUE, signals: [0; 5], switches: [0, 0], threads: 1 })
}
