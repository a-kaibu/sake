//! `shmctl` の命令と、構造体の並び。

use sake_num::low_word;

use super::{LARGEST, MOST_SEGMENTS, PAGE, Segment, Segments};
use crate::errno::Errno;
use crate::pidns;
use crate::userns::View;
use crate::ipc::record::put;
use crate::ipc::{Caller, Entry, Layout, Want};

#[cfg(test)]
mod tests;

/// `shmctl` の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `IPC_RMID`。
    Remove,
    /// `IPC_SET`。
    Set,
    /// `IPC_STAT`。
    Stat,
    /// `IPC_INFO`。
    Limits,
    /// `SHM_LOCK`。
    Lock,
    /// `SHM_UNLOCK`。
    Unlock,
    /// `SHM_STAT` (番号でなく場所で引く)。
    ByPlace,
    /// `SHM_INFO`。
    Usage,
    /// `SHM_STAT_ANY` (場所で引き、読む権限を問わない)。
    AnyByPlace,
}

impl Command {
    /// 命令 `command`。
    ///
    /// # 契約
    /// - 拒む: 知らない命令なら EINVAL
    /// - 後: 命令 @test(sake-linux-core ipc::shm::control::tests::commands_are_numbered)
    pub const fn requested(command: u32) -> Result<Command, Errno> {
        Ok(match command {
            0 => Command::Remove,
            1 => Command::Set,
            2 => Command::Stat,
            3 => Command::Limits,
            11 => Command::Lock,
            12 => Command::Unlock,
            13 => Command::ByPlace,
            14 => Command::Usage,
            15 => Command::AnyByPlace,
            _ => return Err(Errno::Invalid),
        })
    }
}

/// `shmid_ds` の長さ。
#[must_use]
#[flux_rs::spec(fn(Layout) -> usize{v: 48 <= v && v <= 112})]
pub const fn size(layout: Layout) -> usize {
    match layout {
        Layout::Old => 48,
        Layout::Narrow => 84,
        Layout::Wide | Layout::Padded => 112,
    }
}

/// 古い並びの 16 ビットの欄。入らなければ 65535。
fn short(value: u64) -> u16 {
    sake_num::low_half(low_word(value.min(u16::MAX.into())))
}

/// 32 ビットの並びの `long` の欄。入らなければ一番大きい正の値。
fn positive(value: u64) -> u32 {
    low_word(value.min(i32::MAX.unsigned_abs().into()))
}

/// 組の様子の構造体。
fn state(layout: Layout, entry: &Entry<Segment>, reader: View, pids: pidns::View<'_>) -> Vec<u8> {
    let Entry { permission, object: segment } = entry;
    let (maker, last) = (pids.shown(segment.maker).number(), pids.shown(segment.last).number());
    let mut shown = *permission;
    shown.mode |= segment.flags & super::MARKS;
    let mut record = vec![0; size(layout)];
    let to = record.as_mut_slice();
    layout.describe(to, &shown, reader);
    let times = [segment.attached_time, segment.detached_time, segment.changed_time];
    match layout {
        Layout::Old => {
            put(to, 16, &positive(segment.size).to_le_bytes());
            for (at, value) in [20, 24, 28].into_iter().zip(times) {
                put(to, at, &low_word(value).to_le_bytes());
            }
            for (at, value) in [(32, maker.into()), (34, last.into()), (36, segment.attached)] {
                put(to, at, &short(value).to_le_bytes());
            }
        }
        Layout::Narrow => {
            put(to, 36, &low_word(segment.size).to_le_bytes());
            for (at, value) in [40, 48, 56].into_iter().zip(times) {
                put(to, at, &value.to_le_bytes());
            }
            for (at, value) in [(64, maker), (68, last), (72, low_word(segment.attached))] {
                put(to, at, &value.to_le_bytes());
            }
        }
        Layout::Wide | Layout::Padded => {
            put(to, 48, &segment.size.to_le_bytes());
            for (at, value) in [56, 64, 72].into_iter().zip(times) {
                put(to, at, &value.to_le_bytes());
            }
            for (at, value) in [(80, maker), (84, last)] {
                put(to, at, &value.to_le_bytes());
            }
            put(to, 88, &segment.attached.to_le_bytes());
        }
    }
    record
}

impl Segments {
    /// `command` の指す組の様子と、呼び出しの答え。`Stat` は番号、他は場所。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、`AnyByPlace` の他は読めなければ EACCES
    /// - 後: `Stat` は 0、場所で引けば番号と、構造体 @test(sake-linux-core ipc::shm::control::tests::states_round_trip_through_every_layout)
    pub fn described(&self, id: u32, command: Command, layout: Layout, caller: Caller, reader: View, pids: pidns::View<'_>) -> Result<(u32, Vec<u8>), Errno> {
        let (answer, entry) = match command {
            Command::Stat => (0, self.table.get(id)?),
            Command::ByPlace | Command::AnyByPlace => self.table.at(id)?,
            Command::Remove | Command::Set | Command::Limits | Command::Lock | Command::Unlock | Command::Usage => return Err(Errno::Invalid),
        };
        if command != Command::AnyByPlace {
            entry.permission.check(caller, Want::Read)?;
        }
        Ok((answer, state(layout, entry, reader, pids)))
    }

    /// `IPC_INFO` の `shminfo` と、答え (使っている一番後ろの場所)。
    ///
    /// # 契約
    /// - 後: 上限の値。32 ビットの並びに入らない値は切るか一番大きい正の値 @test(sake-linux-core ipc::shm::control::tests::states_round_trip_through_every_layout)
    #[must_use]
    pub fn limits(&self, layout: Layout) -> (u32, Vec<u8>) {
        let values = [LARGEST, 1, MOST_SEGMENTS.into(), MOST_SEGMENTS.into(), LARGEST];
        // (32 ビットの並びは、古いものは 5 欄、新しいものは使わない 4 欄が続く)
        let length = match layout {
            Layout::Old => 20,
            Layout::Narrow => 36,
            Layout::Wide | Layout::Padded => 72,
        };
        let mut record = Vec::with_capacity(length);
        if layout == Layout::Wide {
            for value in values {
                record.extend_from_slice(&value.to_le_bytes());
            }
        } else {
            record.extend_from_slice(&positive(LARGEST).to_le_bytes());
            for value in [1, MOST_SEGMENTS, MOST_SEGMENTS, low_word(LARGEST)] {
                record.extend_from_slice(&value.to_le_bytes());
            }
        }
        record.resize(length, 0);
        (self.table.highest(), record)
    }

    /// `SHM_INFO` の `shm_info` と、答え (使っている一番後ろの場所)。
    ///
    /// # 契約
    /// - 後: 組の数と、ページで数えた大きさの合計と置いてある量 @test(sake-linux-core ipc::shm::control::tests::states_round_trip_through_every_layout)
    #[must_use]
    pub fn usage(&self, layout: Layout, resident: u64) -> (u32, Vec<u8>) {
        let mut total = 0_u64;
        for entry in self.table.iter() {
            total = total.saturating_add(entry.object.span() / PAGE);
        }
        // (先頭は `int` の組の数。後の欄は、合計と置いてある量と、使わない三つの 0)
        let word: usize = if layout == Layout::Wide { 8 } else { 4 };
        let mut record = vec![0; 48];
        record.truncate(word.saturating_mul(6));
        put(&mut record, 0, &low_word(self.count()).to_le_bytes());
        for (at, value) in [word, word.saturating_mul(2)].into_iter().zip([total, resident / PAGE]) {
            if layout == Layout::Wide {
                put(&mut record, at, &value.to_le_bytes());
            } else {
                put(&mut record, at, &low_word(value).to_le_bytes());
            }
        }
        (self.table.highest(), record)
    }
}
