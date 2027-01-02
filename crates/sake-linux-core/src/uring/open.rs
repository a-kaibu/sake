//! ファイルを開く要求 (`IORING_OP_OPENAT`) と状態を読む要求 (`IORING_OP_STATX`) の欄の確かめ。名前は受け付けで読む。

use super::entry::Entry;
use super::operation::{Operation, Unprepared};

/// `IORING_OP_OPENAT`。
pub(super) const OPEN: u8 = 18;
/// `IORING_OP_STATX`。
pub(super) const STATUS: u8 = 21;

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
