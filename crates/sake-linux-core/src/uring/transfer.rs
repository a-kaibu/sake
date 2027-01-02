//! 読み書きの要求の欄の形と確かめ。

use super::entry::Entry;
use super::operation::{Operation, Unprepared};

/// 6.8 の知る `RWF_*` (HIPRI・DSYNC・SYNC・NOWAIT・APPEND)。
const TRANSFER_FLAGS: u32 = 0x1F;

/// 読むか書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// ゲストのメモリへ読む。
    Read,
    /// ゲストのメモリから書く。
    Write,
}

/// 読み書きする位置の欄。位置を持たないもの (パイプ・ソケット・端末) では、0 以上の値を使わない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offset {
    /// -1: 今の位置を使い、進める。
    Current,
    /// 指した位置。今の位置は変わらない。
    At(i64),
    /// -1 でない負の数。位置の無いものでも EINVAL。
    Negative,
}

/// ゲストのメモリの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buffer {
    /// 一つの範囲。
    One {
        /// 番地。
        address: u64,
        /// 長さ。
        length: u32,
    },
    /// `struct iovec` の並び。
    Vector {
        /// 並びの番地。
        address: u64,
        /// 並びの個数。
        count: u32,
    },
    /// 行うときに組から選ぶ (`IOSQE_BUFFER_SELECT`)。
    Selected {
        /// 組。
        group: u16,
        /// 頼んだ長さ。0 は選んだバッファの長さ。
        length: u32,
        /// `readv` の要求。
        vector: bool,
    },
    /// 組から選ぶ `readv`。長さは、受け付けるときに `struct iovec` から読む。
    Listed {
        /// 組。
        group: u16,
        /// 一つの `struct iovec` の番地。
        address: u64,
    },
    /// 登録したバッファの中の範囲 (`READ_FIXED`・`WRITE_FIXED`)。
    Fixed {
        /// 番地。
        address: u64,
        /// 長さ。
        length: u32,
        /// 登録した表の枠。
        index: u16,
    },
    /// 固定したページの中の範囲。`pin` が `None` なら、範囲はバッファに収まらない (EFAULT)。
    Pinned {
        /// 固定の番号。
        pin: Option<u64>,
        /// 固定したページの先頭からの位置。
        offset: u64,
        /// 長さ。
        length: u32,
    },
}

/// 読み書きの旗 (`RWF_*`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferFlags {
    /// 旗は無い。
    None,
    /// 6.8 の知らない旗がある。記述子の確かめの後で EOPNOTSUPP。
    Unknown,
}

/// 読み書きの位置の欄。
const fn offset(field: u64) -> Offset {
    match field.cast_signed() {
        -1 => Offset::Current,
        at @ 0.. => Offset::At(at),
        _ => Offset::Negative,
    }
}

/// 読み書きの欄を確かめる。
pub(super) const fn transfer(entry: &Entry, direction: Direction, buffer: Buffer) -> Result<Operation, Unprepared> {
    // (優先度は、種類 (上の 3 ビット) が無しで値があれば EINVAL。他の指定は sake が持たない)
    if entry.priority != 0 {
        return Err(if entry.priority >> 13 == 0 { Unprepared::Invalid } else { Unprepared::Unheld });
    }
    let flags = if entry.operation_flags == 0 {
        TransferFlags::None
    } else if entry.operation_flags & !TRANSFER_FLAGS != 0 {
        TransferFlags::Unknown
    } else {
        return Err(Unprepared::Unheld);
    };
    Ok(Operation::Transfer { direction, descriptor: entry.descriptor, offset: offset(entry.offset), buffer, flags })
}
