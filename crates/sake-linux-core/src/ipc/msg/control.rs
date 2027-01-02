//! `msgctl` の命令と、構造体の並び。

use sake_num::low_word;

use super::queues::Queues;
use super::{CAPACITY, LARGEST, MOST_QUEUES, Queue};
use crate::errno::Errno;
use crate::pidns;
use crate::userns::View;
use crate::ipc::record::{put, take};
use crate::ipc::{Caller, Entry, Layout, Ownership, Want};

#[cfg(test)]
mod tests;

/// `msgctl` の命令の呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// i386 の `msgctl` (x86-64 の Linux の 32 ビットの呼び出し)。
    Direct,
    /// i386 の `ipc` にまとめた呼び出し。
    Multiplexed,
    /// 64 ビットの `msgctl`。
    Wide,
    /// x86-64 の `semctl` (64 ビットの呼び方で、`semid64_ds` の形だけが違う)。
    Padded,
}

/// `msgctl` の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `IPC_RMID`。
    Remove,
    /// `IPC_SET`。
    Set(Layout),
    /// `IPC_STAT`。
    Stat(Layout),
    /// `MSG_STAT` (番号でなく場所で引く)。
    ByPlace(Layout),
    /// `MSG_STAT_ANY` (場所で引き、読む権限を問わない)。
    AnyByPlace(Layout),
    /// `IPC_INFO`。
    Limits,
    /// `MSG_INFO`。
    Usage,
}

/// `IPC_SET` で替える値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 持ち主と権限。
    pub ownership: Ownership,
    /// 持てる長さ。
    pub capacity: u64,
}

/// 古い並びの 16 ビットの欄の長さと数とプロセス。入らなければ 65535。
fn short(value: u64) -> u16 {
    sake_num::low_half(low_word(value.min(u16::MAX.into())))
}

/// 番号の版 (`IPC_64`)。
const VERSIONED: u32 = 0x100;

impl Command {
    /// 呼び方 `way` の命令 `command`。
    ///
    /// # 契約
    /// - 拒む: 知らない命令なら EINVAL
    /// - 後: 命令と構造体の並び。`ipc` にまとめた呼び出しは版の印で並びを選ぶ。i386 の `msgctl` は版の印のある `IPC_STAT` を `MSG_STAT` と同じにする @test(sake-linux-core ipc::msg::control::tests::commands_follow_the_way)
    pub const fn requested(command: u32, way: Way) -> Result<Command, Errno> {
        let (command, layout) = match way {
            Way::Wide | Way::Padded => (command, Layout::Wide),
            Way::Multiplexed if command & VERSIONED != 0 => (command & !VERSIONED, Layout::Narrow),
            Way::Multiplexed => (command, Layout::Old),
            Way::Direct => match command {
                0x102 => (11, Layout::Narrow),
                0x103 | 0x10b..=0x10d => (command & !VERSIONED, Layout::Narrow),
                _ => (command, Layout::Narrow),
            },
        };
        Ok(match command {
            0 => Command::Remove,
            1 => Command::Set(layout),
            2 => Command::Stat(layout),
            3 => Command::Limits,
            11 => Command::ByPlace(layout),
            12 => Command::Usage,
            13 => Command::AnyByPlace(layout),
            _ => return Err(Errno::Invalid),
        })
    }
}

/// `msqid_ds` の長さ。
#[must_use]
#[flux_rs::spec(fn(Layout) -> usize{v: 56 <= v && v <= 120})]
pub const fn size(layout: Layout) -> usize {
    match layout {
        Layout::Old => 56,
        Layout::Narrow => 88,
        Layout::Wide | Layout::Padded => 120,
    }
}

/// `IPC_SET` の構造体 `record` の、替える値。
///
/// # 契約
/// - 拒む: 短ければ EFAULT
/// - 後: 持ち主と権限と持てる長さ。古い並びは、16 ビットの長さが 0 なら 32 ビットの方 @test(sake-linux-core ipc::msg::control::tests::settings_round_trip_through_every_layout)
pub fn settings(layout: Layout, record: &[u8]) -> Result<Settings, Errno> {
    let ownership = layout.ownership(record)?;
    let capacity = match layout {
        Layout::Old => {
            let capacity = take(record, 48).map(u16::from_le_bytes)?;
            if capacity == 0 { take(record, 40).map(u32::from_le_bytes)?.into() } else { capacity.into() }
        }
        Layout::Narrow => take(record, 68).map(u32::from_le_bytes)?.into(),
        Layout::Wide | Layout::Padded => take(record, 88).map(u64::from_le_bytes)?,
    };
    Ok(Settings { ownership, capacity })
}

/// 列の様子の構造体。
///
/// # 契約
/// - 後: 長さは [`size`]。古い並びに入らない番号は 65534、長さと数は 65535 @test(sake-linux-core ipc::msg::control::tests::settings_round_trip_through_every_layout)
#[must_use]
pub fn state(layout: Layout, entry: &Entry<Queue>, reader: View, pids: pidns::View<'_>) -> Vec<u8> {
    let Entry { permission, object: queue } = entry;
    let (sender, receiver) = (pids.shown(queue.sent.process).number(), pids.shown(queue.received.process).number());
    let (bytes, count, capacity) = (queue.bytes(), sake_num::len64(queue.count()), queue.capacity);
    let mut record = vec![0; size(layout)];
    let to = record.as_mut_slice();
    layout.describe(to, permission, reader);
    match layout {
        Layout::Old => {
            for (at, value) in [(24, queue.sent.time), (28, queue.received.time), (32, queue.changed)] {
                put(to, at, &low_word(value).to_le_bytes());
            }
            for (at, value) in [(44, bytes), (46, count), (48, capacity), (50, sender.into()), (52, receiver.into())] {
                put(to, at, &short(value).to_le_bytes());
            }
        }
        Layout::Narrow | Layout::Wide | Layout::Padded => {
            let (times, counts, processes): ([usize; 3], [usize; 3], [usize; 2]) = if matches!(layout, Layout::Narrow) { ([36, 44, 52], [60, 64, 68], [72, 76]) } else { ([48, 56, 64], [72, 80, 88], [96, 100]) };
            for (at, value) in times.into_iter().zip([queue.sent.time, queue.received.time, queue.changed]) {
                put(to, at, &value.to_le_bytes());
            }
            for (at, value) in counts.into_iter().zip([bytes, count, capacity]) {
                if matches!(layout, Layout::Narrow) {
                    put(to, at, &low_word(value).to_le_bytes());
                } else {
                    put(to, at, &value.to_le_bytes());
                }
            }
            for (at, value) in processes.into_iter().zip([sender, receiver]) {
                put(to, at, &value.to_le_bytes());
            }
        }
    }
    record
}

impl Queues {
    /// `command` の指す列の様子と、呼び出しの答え。`Stat` は番号、他は場所。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、`AnyByPlace` の他は読めなければ EACCES
    /// - 後: `Stat` は 0、場所で引けば番号と、構造体 @test(sake-linux-core ipc::msg::control::tests::commands_follow_the_way)
    pub fn described(&self, id: u32, command: Command, caller: Caller, reader: View, pids: pidns::View<'_>) -> Result<(u32, Vec<u8>), Errno> {
        let (answer, entry, layout) = match command {
            Command::Stat(layout) => (0, self.table.get(id)?, layout),
            Command::ByPlace(layout) | Command::AnyByPlace(layout) => {
                let (found, entry) = self.table.at(id)?;
                (found, entry, layout)
            }
            Command::Remove | Command::Set(_) | Command::Limits | Command::Usage => return Err(Errno::Invalid),
        };
        if !matches!(command, Command::AnyByPlace(_)) {
            entry.permission.check(caller, Want::Read)?;
        }
        Ok((answer, state(layout, entry, reader, pids)))
    }

    /// `IPC_SET`。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM、特権なしに上限を超える長さは EPERM、無い利用者は EINVAL
    /// - 後: 持ち主と権限と長さを替え、待つ呼び出しは確かめ直す @test(sake-linux-core ipc::msg::control::tests::commands_follow_the_way)
    pub fn configure(&mut self, id: u32, settings: Settings, caller: Caller, reader: View, now: u64) -> Result<(), Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.governs(caller)?;
        if settings.capacity > CAPACITY && caller.user.number() != 0 {
            return Err(Errno::NotPermitted);
        }
        entry.permission.hand_over(settings.ownership, reader)?;
        entry.object.capacity = settings.capacity;
        entry.object.changed = now;
        self.wake(id);
        Ok(())
    }

    /// `IPC_INFO` と `MSG_INFO` の `msginfo` と、答え (使っている一番後ろの場所)。
    ///
    /// # 契約
    /// - 後: `MSG_INFO` は上限の代わりに、列と伝文の数と長さの合計を持つ欄がある @test(sake-linux-core ipc::msg::control::tests::commands_follow_the_way)
    #[must_use]
    pub fn limits(&self, usage: bool) -> (u32, [u8; 32]) {
        let (mut pool, mut map, mut held) = (MOST_QUEUES.saturating_mul(low_word(CAPACITY) / 1024), low_word(CAPACITY), low_word(CAPACITY));
        if usage {
            let (mut messages, mut bytes) = (0_u64, 0_u64);
            for entry in self.table.iter() {
                messages = messages.saturating_add(sake_num::len64(entry.object.count()));
                bytes = bytes.saturating_add(entry.object.bytes());
            }
            pool = low_word(sake_num::len64(self.table.len()));
            map = low_word(messages);
            held = low_word(bytes);
        }
        let mut record = [0; 32];
        let values = [pool, map, low_word(sake_num::len64(LARGEST)), low_word(CAPACITY), MOST_QUEUES, 16, held];
        for (at, value) in (0..).step_by(4).zip(values) {
            put(&mut record, at, &value.to_le_bytes());
        }
        put(&mut record, 28, &u16::MAX.to_le_bytes());
        (self.table.highest(), record)
    }
}
