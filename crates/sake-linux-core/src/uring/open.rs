//! ファイルを開く要求 (`IORING_OP_OPENAT`)、状態を読む要求 (`IORING_OP_STATX`)、epoll の登録 (`IORING_OP_EPOLL_CTL`) の欄の確かめ。
//! ゲストのメモリの名前と事象は受け付けで読む。

use super::entry::Entry;
use super::operation::{Operation, Unprepared};

/// `IORING_OP_OPENAT`。
pub(super) const OPEN: u8 = 18;
/// `IORING_OP_STATX`。
pub(super) const STATUS: u8 = 21;

/// `IORING_OP_EPOLL_CTL`。
pub(super) const CONTROL: u8 = 29;

/// `epoll_ctl` の欄を確かめる。
pub(super) const fn control(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.buffer_index != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    let [a, b, c, d, ..] = entry.offset.to_le_bytes();
    Ok(Operation::EpollControl { epoll: entry.descriptor, operation: entry.length, descriptor: i32::from_le_bytes([a, b, c, d]), address: entry.address })
}

/// `openat` の欄を確かめる。`fixed` は `IOSQE_FIXED_FILE`。登録した表の枠へ開く指定は持たない。
pub(super) const fn open(entry: &Entry, fixed: bool) -> Result<Operation, Unprepared> {
    if entry.buffer_index != 0 {
        return Err(Unprepared::Invalid);
    }
    if fixed {
        return Err(Unprepared::BadDescriptor);
    }
    if entry.file_index != 0 {
        return Err(Unprepared::Unheld);
    }
    Ok(Operation::Open { directory: entry.descriptor, address: entry.address, flags: entry.operation_flags, mode: entry.length })
}

/// `statx` の欄を確かめる。旗と欄の指定は、行うときに確かめる。
pub(super) const fn status(entry: &Entry, fixed: bool) -> Result<Operation, Unprepared> {
    if entry.buffer_index != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    if fixed {
        return Err(Unprepared::BadDescriptor);
    }
    Ok(Operation::Stat { directory: entry.descriptor, address: entry.address, flags: entry.operation_flags, mask: entry.length, answer: entry.offset })
}
