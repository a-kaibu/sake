//! 時間切れ (`IORING_OP_TIMEOUT`) と、その取り消し・時刻の付け直しの欄の確かめ。

use super::entry::Entry;
use super::operation::{Operation, Unprepared};
use super::timers::Timebase;

/// `IORING_OP_TIMEOUT`。
pub(super) const TIMEOUT: u8 = 11;
/// `IORING_OP_TIMEOUT_REMOVE`。
pub(super) const REMOVE: u8 = 12;
/// `IORING_OP_LINK_TIMEOUT`。
pub const LINK_TIMEOUT: u8 = 15;
/// `IORING_TIMEOUT_ABS`。
const ABSOLUTE: u32 = 1;
/// `IORING_TIMEOUT_UPDATE`。
const UPDATE: u32 = 1 << 1;
/// `IORING_TIMEOUT_BOOTTIME`。
const BOOT_TIME: u32 = 1 << 2;
/// `IORING_TIMEOUT_REALTIME`。
const REAL_TIME: u32 = 1 << 3;
/// `IORING_LINK_TIMEOUT_UPDATE`。
const LINKED_UPDATE: u32 = 1 << 4;
/// `IORING_TIMEOUT_ETIME_SUCCESS`。
const EXPIRY_SUCCEEDS: u32 = 1 << 5;
/// `IORING_TIMEOUT_MULTISHOT`。
const MULTISHOT: u32 = 1 << 6;

/// 時間切れの要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeoutRequest {
    /// `struct __kernel_timespec` の番地。
    pub address: u64,
    /// この数だけほかの答えが置かれれば、成功で終わる。0 なら時刻だけ。
    pub count: u32,
    /// 時計。
    pub clock: Timebase,
    /// 時刻が、長さではなく時計の指す時刻か。
    pub absolute: bool,
    /// 時刻が来たことを成功にする。
    pub expiry_succeeds: bool,
    /// 時刻が来るたびに答えを置いて待ち続ける (`IORING_TIMEOUT_MULTISHOT`)。`count` はその回数で、0 なら限りなし。
    pub repeating: bool,
}

/// 連結の時間切れの要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkRequest {
    /// `struct __kernel_timespec` の番地。
    pub address: u64,
    /// 時計。
    pub clock: Timebase,
    /// 時刻が、時計の指す時刻か。
    pub absolute: bool,
}

/// 時刻の付け直し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    /// 新しい `struct __kernel_timespec` の番地。
    pub address: u64,
    /// 時刻が時計の指す時刻か。
    pub absolute: bool,
    /// 連ねた時間切れを付け直す指定。
    pub linked: bool,
}

/// 時間切れの要求の欄を確かめる。
pub(super) const fn timeout(entry: &Entry) -> Result<Operation, Unprepared> {
    let flags = entry.operation_flags;
    if entry.buffer_index != 0 || entry.file_index != 0 || entry.length != 1 {
        return Err(Unprepared::Invalid);
    }
    if flags & !(ABSOLUTE | BOOT_TIME | REAL_TIME | EXPIRY_SUCCEEDS | MULTISHOT) != 0 || flags & (BOOT_TIME | REAL_TIME) == BOOT_TIME | REAL_TIME {
        return Err(Unprepared::Invalid);
    }
    // (繰り返しは、長さで待つものだけ)
    if flags & MULTISHOT != 0 && flags & ABSOLUTE != 0 {
        return Err(Unprepared::Invalid);
    }
    let [a, b, c, d, ..] = entry.offset.to_le_bytes();
    Ok(Operation::Timeout(TimeoutRequest {
        address: entry.address,
        count: u32::from_le_bytes([a, b, c, d]),
        clock: if flags & REAL_TIME != 0 {
            Timebase::Real
        } else if flags & BOOT_TIME != 0 {
            Timebase::Boot
        } else {
            Timebase::Monotonic
        },
        absolute: flags & ABSOLUTE != 0,
        expiry_succeeds: flags & EXPIRY_SUCCEEDS != 0,
        repeating: flags & MULTISHOT != 0,
    }))
}

/// 連結の時間切れの欄を確かめる。時間切れと同じで、数は指せない。成功にする指定と繰り返す指定は受け付け、使わない。
pub(super) const fn linked(entry: &Entry) -> Result<Operation, Unprepared> {
    if entry.offset != 0 {
        return Err(Unprepared::Invalid);
    }
    match timeout(entry) {
        Ok(Operation::Timeout(TimeoutRequest { address, clock, absolute, .. })) => Ok(Operation::LinkTimeout(LinkRequest { address, clock, absolute })),
        other => other,
    }
}

/// 時間切れを取り消すか付け直す要求の欄を確かめる。`fixed` は `IOSQE_FIXED_FILE`。
pub(super) const fn removal(entry: &Entry, fixed: bool) -> Result<Operation, Unprepared> {
    let flags = entry.operation_flags;
    if fixed || entry.buffer_index != 0 || entry.length != 0 || entry.file_index != 0 {
        return Err(Unprepared::Invalid);
    }
    let update = if flags & (UPDATE | LINKED_UPDATE) != 0 {
        if flags & !(UPDATE | LINKED_UPDATE | ABSOLUTE) != 0 {
            return Err(Unprepared::Invalid);
        }
        Some(Update { address: entry.offset, absolute: flags & ABSOLUTE != 0, linked: flags & LINKED_UPDATE != 0 })
    } else if flags != 0 {
        return Err(Unprepared::Invalid);
    } else {
        None
    };
    Ok(Operation::TimeoutRemove { target: entry.address, update })
}
