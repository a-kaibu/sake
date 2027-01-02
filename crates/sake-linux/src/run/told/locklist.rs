//! `/proc/locks` の中身を、持たれている鍵から作る。

use sake_files::store::Store;
use sake_files::{Extent, Lock, LockKind};
use sake_linux_core::locks::listed;

use super::super::broken;
use crate::calls;
use crate::calls::stat::shown_inode;
use crate::disk::Disk;
use crate::end::End;

/// `/proc/locks`。
pub(super) fn proc_locks<S: Store>(disk: &Disk<S>) -> Result<Vec<u8>, End> {
    let mut lines = Vec::new();
    for held in disk.files.locks_listed().map_err(broken)? {
        let file = listed::Inode { device: calls::volume::mount(held.mounted).device(), number: shown_inode(&held.shown) };
        let mut waiters = Vec::new();
        for waiter in &held.waiters {
            waiters.push(lock_line(waiter.kind, (waiter.lock, Some(waiter.pid)), waiter.extent));
        }
        lines.push(listed::Listing { line: lock_line(held.kind, (held.lock, held.pid), held.extent), file, waiters });
    }
    Ok(listed::listed(&lines))
}

/// `/proc/locks` の鍵一つ。
const fn lock_line(kind: LockKind, (lock, pid): (Lock, Option<u32>), extent: Extent) -> listed::Line {
    let family = match kind {
        LockKind::Flock => listed::Family::Flock,
        LockKind::Posix => listed::Family::Posix,
        LockKind::Ofd => listed::Family::Ofd,
    };
    let exclusive = match lock {
        Lock::Shared => false,
        Lock::Exclusive => true,
    };
    listed::Line { family, exclusive, pid, first: extent.first, last: extent.last }
}
