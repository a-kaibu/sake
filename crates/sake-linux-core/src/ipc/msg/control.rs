//! `msgctl` の命令と、構造体の並び。

use sake_num::low_word;

use super::queues::Queues;
use super::{CAPACITY, LARGEST, MOST_QUEUES, Queue};
use crate::errno::Errno;
use crate::ipc::{Credentials, Entry, Permission, Want};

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
}

/// `msqid_ds` の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// i386 の古い `msqid_ds` (番号は 16 ビット)。
    Old,
    /// i386 の `msqid64_ds`。
    Narrow,
    /// 64 ビットの `msqid64_ds`。
    Wide,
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
    /// 持ち主。
    pub owner: Credentials,
    /// 権限。
    pub mode: u32,
    /// 持てる長さ。
    pub capacity: u64,
}

/// `at` からの `value`。
fn put(record: &mut [u8], at: usize, value: &[u8]) {
    for (held, byte) in record.iter_mut().skip(at).zip(value) {
        *held = *byte;
    }
}

/// `at` からの `N` バイト。
fn take<const N: usize>(record: &[u8], at: usize) -> Result<[u8; N], Errno> {
    record.get(at..).and_then(<[u8]>::first_chunk).copied().ok_or(Errno::BadAddress)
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
            Way::Wide => (command, Layout::Wide),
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

impl Layout {
    /// 構造体の長さ。
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{v: 56 <= v && v <= 120})]
    pub const fn size(self) -> usize {
        match self {
            Layout::Old => 56,
            Layout::Narrow => 88,
            Layout::Wide => 120,
        }
    }

    /// `IPC_SET` の構造体 `record` の、替える値。
    ///
    /// # 契約
    /// - 拒む: 短ければ EFAULT
    /// - 後: 持ち主と権限と持てる長さ。古い並びは、16 ビットの長さが 0 なら 32 ビットの方 @test(sake-linux-core ipc::msg::control::tests::settings_round_trip_through_every_layout)
    pub fn settings(self, record: &[u8]) -> Result<Settings, Errno> {
        let short = |at| take(record, at).map(|bytes| u32::from(u16::from_le_bytes(bytes)));
        let word = |at| take(record, at).map(u32::from_le_bytes);
        Ok(match self {
            Layout::Old => {
                let capacity = short(48)?;
                let capacity = if capacity == 0 { word(40)? } else { capacity };
                Settings { owner: Credentials { user: short(4)?, group: short(6)? }, mode: short(12)?, capacity: capacity.into() }
            }
            Layout::Narrow => Settings { owner: Credentials { user: word(4)?, group: word(8)? }, mode: short(20)?, capacity: word(68)?.into() },
            Layout::Wide => Settings { owner: Credentials { user: word(4)?, group: word(8)? }, mode: word(20)?, capacity: u64::from_le_bytes(take(record, 88)?) },
        })
    }

    /// 列の様子の構造体。
    ///
    /// # 契約
    /// - 後: 長さは [`Layout::size`]。古い並びに入らない番号は 65534、長さと数は 65535 @test(sake-linux-core ipc::msg::control::tests::settings_round_trip_through_every_layout)
    #[must_use]
    pub fn state(self, entry: &Entry<Queue>) -> Vec<u8> {
        let Entry { permission, object } = entry;
        let Permission { key, owner, creator, mode } = *permission;
        let queue = object;
        let (bytes, count, capacity) = (queue.bytes(), sake_num::len64(queue.count()), queue.capacity);
        let mut record = vec![0; self.size()];
        let to = record.as_mut_slice();
        put(to, 0, &key.to_le_bytes());
        match self {
            Layout::Old => {
                for (at, value) in [(4, owner.user), (6, owner.group), (8, creator.user), (10, creator.group)] {
                    let value = if value > u32::from(u16::MAX) { 65534 } else { sake_num::low_half(value) };
                    put(to, at, &value.to_le_bytes());
                }
                put(to, 12, &mode.to_le_bytes());
                for (at, value) in [(24, queue.sent.time), (28, queue.received.time), (32, queue.changed)] {
                    put(to, at, &low_word(value).to_le_bytes());
                }
                for (at, value) in [(44, bytes), (46, count), (48, capacity), (50, queue.sent.process.into()), (52, queue.received.process.into())] {
                    put(to, at, &short(value).to_le_bytes());
                }
            }
            Layout::Narrow | Layout::Wide => {
                for (at, value) in [(4, owner.user), (8, owner.group), (12, creator.user), (16, creator.group)] {
                    put(to, at, &value.to_le_bytes());
                }
                put(to, 20, &mode.to_le_bytes());
                let (times, counts, processes): ([usize; 3], [usize; 3], [usize; 2]) = if matches!(self, Layout::Narrow) { ([36, 44, 52], [60, 64, 68], [72, 76]) } else { ([48, 56, 64], [72, 80, 88], [96, 100]) };
                for (at, value) in times.into_iter().zip([queue.sent.time, queue.received.time, queue.changed]) {
                    put(to, at, &value.to_le_bytes());
                }
                for (at, value) in counts.into_iter().zip([bytes, count, capacity]) {
                    if matches!(self, Layout::Narrow) {
                        put(to, at, &low_word(value).to_le_bytes());
                    } else {
                        put(to, at, &value.to_le_bytes());
                    }
                }
                for (at, value) in processes.into_iter().zip([queue.sent.process, queue.received.process]) {
                    put(to, at, &value.to_le_bytes());
                }
            }
        }
        record
    }
}

impl Queues {
    /// `command` の指す列の様子と、呼び出しの答え。`Stat` は番号、他は場所。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、`AnyByPlace` の他は読めなければ EACCES
    /// - 後: `Stat` は 0、場所で引けば番号と、構造体 @test(sake-linux-core ipc::msg::control::tests::commands_follow_the_way)
    pub fn described(&self, id: u32, command: Command, caller: Credentials) -> Result<(u32, Vec<u8>), Errno> {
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
        Ok((answer, layout.state(entry)))
    }

    /// `IPC_SET`。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM、特権なしに上限を超える長さは EPERM、無い利用者は EINVAL
    /// - 後: 持ち主と権限と長さを替え、待つ呼び出しは確かめ直す @test(sake-linux-core ipc::msg::control::tests::commands_follow_the_way)
    pub fn configure(&mut self, id: u32, settings: Settings, caller: Credentials, now: u64) -> Result<(), Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.governs(caller)?;
        if settings.capacity > CAPACITY && caller.user != 0 {
            return Err(Errno::NotPermitted);
        }
        if settings.owner.user == u32::MAX || settings.owner.group == u32::MAX {
            return Err(Errno::Invalid);
        }
        entry.permission.owner = settings.owner;
        entry.permission.mode = u16::try_from(settings.mode & 0o777).map_err(|_| Errno::Invalid)?;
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
