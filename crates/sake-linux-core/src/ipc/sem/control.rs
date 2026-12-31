//! `semctl` の命令と、構造体の並び。

use sake_num::low_word;

use super::Set;
use crate::errno::Errno;
use crate::userns::View;
use crate::ipc::msg::Way;
use crate::ipc::record::put;
use crate::ipc::{Entry, Layout};

mod answers;
#[cfg(test)]
mod tests;

/// `semctl` の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `IPC_RMID`。
    Remove,
    /// `IPC_SET`。
    Set(Layout),
    /// `IPC_STAT`。
    Stat(Layout),
    /// `SEM_STAT` (場所で引く)。
    ByPlace(Layout),
    /// `SEM_STAT_ANY` (場所で引き、読む権限を問わない)。
    AnyByPlace(Layout),
    /// `IPC_INFO`。
    Limits,
    /// `SEM_INFO`。
    Usage,
    /// `GETPID`。
    Process,
    /// `GETVAL`。
    Value,
    /// `GETALL`。
    Values,
    /// `GETNCNT`。
    Waiting,
    /// `GETZCNT`。
    WaitingZero,
    /// `SETVAL`。
    Assign,
    /// `SETALL`。
    AssignAll,
}

/// 組の中の一つのセマフォ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// 組の番号。
    pub set: u32,
    /// 組の中の番号。
    pub number: u32,
}

/// 番号の版 (`IPC_64`)。
const VERSIONED: u32 = 0x100;

impl Command {
    /// 呼び方 `way` の命令 `command`。
    ///
    /// # 契約
    /// - 拒む: 知らない命令なら EINVAL
    /// - 後: 命令と構造体の並び。`ipc` にまとめた呼び出しは版の印で並びを選ぶ。i386 の `semctl` が版の印を受けるのは、`IPC_STAT` (`SEM_STAT` と同じ)、`IPC_INFO`、`SETVAL`、`SEM_STAT`、`SEM_INFO`、`SEM_STAT_ANY` だけ @test(sake-linux-core ipc::sem::control::tests::commands_follow_the_way)
    pub const fn requested(command: u32, way: Way) -> Result<Command, Errno> {
        let (command, layout) = match way {
            Way::Wide => (command, Layout::Wide),
            Way::Padded => (command, Layout::Padded),
            Way::Multiplexed if command & VERSIONED != 0 => (command & !VERSIONED, Layout::Narrow),
            Way::Multiplexed => (command, Layout::Old),
            Way::Direct => match command {
                0x102 => (18, Layout::Narrow),
                0x103 | 0x110 | 0x112..=0x114 => (command & !VERSIONED, Layout::Narrow),
                _ => (command, Layout::Narrow),
            },
        };
        Ok(match command {
            0 => Command::Remove,
            1 => Command::Set(layout),
            2 => Command::Stat(layout),
            3 => Command::Limits,
            11 => Command::Process,
            12 => Command::Value,
            13 => Command::Values,
            14 => Command::Waiting,
            15 => Command::WaitingZero,
            16 => Command::Assign,
            17 => Command::AssignAll,
            18 => Command::ByPlace(layout),
            19 => Command::Usage,
            20 => Command::AnyByPlace(layout),
            _ => return Err(Errno::Invalid),
        })
    }
}

/// `semid_ds` の長さ。
#[must_use]
#[flux_rs::spec(fn(Layout) -> usize{v: 44 <= v && v <= 104})]
pub const fn size(layout: Layout) -> usize {
    match layout {
        Layout::Old => 44,
        Layout::Narrow => 64,
        Layout::Wide => 88,
        Layout::Padded => 104,
    }
}

/// 組の様子の構造体。
///
/// # 契約
/// - 後: 長さは [`size`] @test(sake-linux-core ipc::sem::control::tests::settings_round_trip_through_every_layout)
#[must_use]
pub fn state(layout: Layout, entry: &Entry<Set>, reader: View) -> Vec<u8> {
    let Entry { permission, object: set } = entry;
    let count = low_word(sake_num::len64(set.semaphores.len()));
    let mut record = vec![0; size(layout)];
    let to = record.as_mut_slice();
    layout.describe(to, permission, reader);
    match layout {
        Layout::Old => {
            for (at, time) in [(16, set.operated), (20, set.changed)] {
                put(to, at, &low_word(time).to_le_bytes());
            }
            put(to, 40, &sake_num::low_half(count).to_le_bytes());
        }
        Layout::Narrow | Layout::Wide | Layout::Padded => {
            let [operated, changed, semaphores] = match layout {
                Layout::Narrow => [36, 44, 52],
                Layout::Padded => [48, 64, 80],
                Layout::Old | Layout::Wide => [48, 56, 64],
            };
            put(to, operated, &set.operated.to_le_bytes());
            put(to, changed, &set.changed.to_le_bytes());
            put(to, semaphores, &count.to_le_bytes());
        }
    }
    record
}
