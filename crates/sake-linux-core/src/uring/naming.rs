//! 名前を作り、消し、替える要求 (`IORING_OP_RENAMEAT`・`UNLINKAT`・`MKDIRAT`・`SYMLINKAT`・`LINKAT`) の欄の確かめ。
//! 名前は受け付けで読む。

use super::entry::Entry;
use super::operation::{Operation, Unprepared};

/// `IORING_OP_RENAMEAT`。
pub(super) const RENAME: u8 = 35;
/// `IORING_OP_UNLINKAT`。
pub(super) const UNLINK: u8 = 36;
/// `IORING_OP_MKDIRAT`。
pub(super) const DIRECTORY: u8 = 37;
/// `IORING_OP_SYMLINKAT`。
pub(super) const SYMLINK: u8 = 38;
/// `IORING_OP_LINKAT`。
pub(super) const LINK: u8 = 39;
/// `AT_REMOVEDIR`。
const REMOVE_DIRECTORY: u32 = 0x200;

/// ディレクトリの記述子と名前の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// 名前の始まる所の記述子。
    pub directory: i32,
    /// 名前の番地。
    pub address: u64,
}

/// 名前を変える操作。旗は行うときに確かめる (`unlinkat` の旗は受け付けで確かめる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameChange {
    /// `renameat2`。
    Rename {
        /// 元の名前。
        from: Named,
        /// 行き先の名前。
        to: Named,
        /// `RENAME_*`。
        flags: u32,
    },
    /// `unlinkat`。
    Remove {
        /// 消す名前。
        at: Named,
        /// `AT_REMOVEDIR` か 0。
        flags: u32,
    },
    /// `mkdirat`。
    MakeDirectory {
        /// 作る名前。
        at: Named,
        /// 権限。
        mode: u32,
    },
    /// `symlinkat`。
    Symlink {
        /// 指す名前の番地。
        target: u64,
        /// 作るリンクの名前。
        link: Named,
    },
    /// `linkat`。
    Link {
        /// 元の名前。
        from: Named,
        /// 増やす名前。
        to: Named,
        /// `AT_*`。
        flags: u32,
    },
}

impl NameChange {
    /// 操作の番号。
    pub(super) const fn opcode(self) -> u8 {
        match self {
            NameChange::Rename { .. } => RENAME,
            NameChange::Remove { .. } => UNLINK,
            NameChange::MakeDirectory { .. } => DIRECTORY,
            NameChange::Symlink { .. } => SYMLINK,
            NameChange::Link { .. } => LINK,
        }
    }
}

/// `opcode` が名前を変える操作の欄を確かめる。`fixed` は `IOSQE_FIXED_FILE`。
pub(super) const fn prepare(entry: &Entry, fixed: bool) -> Result<Operation, Unprepared> {
    let first = Named { directory: entry.descriptor, address: entry.address };
    // 第二の名前の始まる所は長さの欄。
    let [a, b, c, d] = entry.length.to_le_bytes();
    let second = Named { directory: i32::from_le_bytes([a, b, c, d]), address: entry.offset };
    let stray = match entry.opcode {
        UNLINK => entry.offset != 0 || entry.length != 0,
        DIRECTORY => entry.offset != 0 || entry.operation_flags != 0,
        SYMLINK => entry.length != 0 || entry.operation_flags != 0,
        _ => false,
    };
    if stray || entry.buffer_index != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    if fixed {
        return Err(Unprepared::BadDescriptor);
    }
    let change = match entry.opcode {
        RENAME => NameChange::Rename { from: first, to: second, flags: entry.operation_flags },
        UNLINK if entry.operation_flags & !REMOVE_DIRECTORY != 0 => return Err(Unprepared::Invalid),
        UNLINK => NameChange::Remove { at: first, flags: entry.operation_flags },
        DIRECTORY => NameChange::MakeDirectory { at: first, mode: entry.length },
        SYMLINK => NameChange::Symlink { target: entry.address, link: Named { directory: entry.descriptor, address: entry.offset } },
        _ => NameChange::Link { from: first, to: second, flags: entry.operation_flags },
    };
    Ok(Operation::Names(change))
}
