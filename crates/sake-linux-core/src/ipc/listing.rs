//! `/proc/sysvipc` の下の、組の一覧。欄の幅は Linux のもの。番号は、読むプロセスの利用者の名前空間のもの。

use super::msg;
use super::sem;
use super::shm::{Backing, Segments};
use super::Permission;
use crate::userns::View;

/// 持ち主と作った者の、利用者とグループの欄。
fn owners(permission: &Permission, view: View) -> String {
    let (owner, creator) = (permission.owner, permission.creator);
    format!("{:>5} {:>5} {:>5} {:>5}", view.users.seen(owner.user), view.groups.seen(owner.group), view.users.seen(creator.user), view.groups.seen(creator.group))
}

/// 初めの三つの欄。鍵は符号つき。
fn naming(permission: &Permission, id: u32, mode: u16) -> String {
    format!("{:>10} {:>10} {:>5o}", permission.key.cast_signed(), id, mode)
}

/// `/proc/sysvipc/msg`。
///
/// # 契約
/// - 後: 見出しと、列ごとの一行 @test(sysv_listings_match_linux)
#[must_use]
pub fn messages(queues: &msg::Queues, view: View) -> Vec<u8> {
    let mut text = String::from("       key      msqid perms      cbytes       qnum lspid lrpid   uid   gid  cuid  cgid      stime      rtime      ctime\n");
    for (id, entry) in queues.table.numbered() {
        let (permission, queue) = (&entry.permission, &entry.object);
        let (named, owned) = (naming(permission, id, permission.mode), owners(permission, view));
        text.push_str(&format!("{named} {:>11} {:>10} {:>5} {:>5} {owned} {:>10} {:>10} {:>10}\n", queue.bytes, queue.messages.len(), queue.sent.process, queue.received.process, queue.sent.time, queue.received.time, queue.changed));
    }
    text.into_bytes()
}

/// `/proc/sysvipc/sem`。
///
/// # 契約
/// - 後: 見出しと、組ごとの一行 @test(sysv_listings_match_linux)
#[must_use]
pub fn semaphores(queues: &sem::Queues, view: View) -> Vec<u8> {
    let mut text = String::from("       key      semid perms      nsems   uid   gid  cuid  cgid      otime      ctime\n");
    for (id, entry) in queues.table.numbered() {
        let (permission, set) = (&entry.permission, &entry.object);
        let (named, owned) = (naming(permission, id, permission.mode), owners(permission, view));
        text.push_str(&format!("{named} {:>10} {owned} {:>10} {:>10}\n", set.semaphores.len(), set.operated, set.changed));
    }
    text.into_bytes()
}

/// `/proc/sysvipc/shm`。`resident` は、内容の置いた量。スワップは持たない。
///
/// # 契約
/// - 後: 見出しと、組ごとの一行。権限には、消す印と押さえる印も入る @test(sysv_listings_match_linux)
#[must_use]
pub fn segments(segments: &Segments, view: View, resident: impl Fn(Backing) -> u64) -> Vec<u8> {
    let mut text = String::from("       key      shmid perms                  size  cpid  lpid nattch   uid   gid  cuid  cgid      atime      dtime      ctime                   rss                  swap\n");
    for (id, entry) in segments.table.numbered() {
        let (permission, segment) = (&entry.permission, &entry.object);
        let (named, owned) = (naming(permission, id, permission.mode | segment.flags & super::shm::MARKS), owners(permission, view));
        text.push_str(&format!("{named} {:>21} {:>5} {:>5} {:>6} {owned} {:>10} {:>10} {:>10} {:>21} {:>21}\n", segment.size, segment.maker, segment.last, segment.attached, segment.attached_time, segment.detached_time, segment.changed_time, resident(segment.backing), 0));
    }
    text.into_bytes()
}
