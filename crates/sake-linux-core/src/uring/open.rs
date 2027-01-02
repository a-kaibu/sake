//! ファイルを開く要求 (`IORING_OP_OPENAT`)、状態を読む要求 (`IORING_OP_STATX`)、epoll の登録 (`IORING_OP_EPOLL_CTL`) の欄の確かめ。
//! ゲストのメモリの名前と事象は受け付けで読む。

use super::slots::Destination;
use crate::errno::Errno;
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
    Ok(Operation::Open { directory: entry.descriptor, address: entry.address, flags: entry.operation_flags, mode: entry.length, into: Destination::named(entry.file_index) })
}

/// `O_CLOEXEC`。
const CLOSE_ON_EXEC: u32 = 0o2_000_000;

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

/// 枠に開く指定は `O_CLOEXEC` と一緒には使えない。Linux は名前を読んだ後で確かめる。
///
/// # 契約
/// - 拒む: 両方の指定は EINVAL
/// - 後: それ以外は通す @test(sake-linux-core uring::tests::opening::slots_refuse_close_on_exec)
///
/// # Errors
///
/// 上の条件。
pub const fn admits_destination(into: Option<Destination>, flags: u32) -> Result<(), Errno> {
    if into.is_some() && flags & CLOSE_ON_EXEC != 0 {
        return Err(Errno::Invalid);
    }
    Ok(())
}
