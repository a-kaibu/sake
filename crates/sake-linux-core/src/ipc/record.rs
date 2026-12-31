//! `ipc_perm` を含む構造体の並びの共通の部分。

use super::{Credentials, Permission};
use crate::errno::Errno;

/// `msqid_ds`・`semid_ds` などの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// i386 の古い並び (番号は 16 ビット)。
    Old,
    /// i386 の `*id64_ds`。
    Narrow,
    /// 64 ビットの `*id64_ds`。
    Wide,
    /// x86-64 の `semid64_ds` (時刻の欄の後に空きがある)。`ipc_perm` は [`Layout::Wide`] と同じ。
    Padded,
}

/// `IPC_SET` の構造体の、持ち主と権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ownership {
    /// 持ち主。
    pub owner: Credentials,
    /// 権限。
    pub mode: u32,
}

/// `at` からの `value`。
pub(super) fn put(record: &mut [u8], at: usize, value: &[u8]) {
    for (held, byte) in record.iter_mut().skip(at).zip(value) {
        *held = *byte;
    }
}

/// `at` からの `N` バイト。
pub(super) fn take<const N: usize>(record: &[u8], at: usize) -> Result<[u8; N], Errno> {
    record.get(at..).and_then(<[u8]>::first_chunk).copied().ok_or(Errno::BadAddress)
}

/// `at` からの 16 ビットの数。
pub(super) fn short(record: &[u8], at: usize) -> Result<u32, Errno> {
    take(record, at).map(|bytes| u32::from(u16::from_le_bytes(bytes)))
}

/// `at` からの 32 ビットの数。
pub(super) fn word(record: &[u8], at: usize) -> Result<u32, Errno> {
    take(record, at).map(u32::from_le_bytes)
}

impl Layout {
    /// 構造体の先頭の `ipc_perm` から、持ち主と権限を読む。
    ///
    /// # 契約
    /// - 拒む: 短ければ EFAULT
    /// - 後: 持ち主と権限 @test(sake-linux-core ipc::tests::ownership_round_trips_through_every_layout)
    pub fn ownership(self, record: &[u8]) -> Result<Ownership, Errno> {
        Ok(match self {
            Layout::Old => Ownership { owner: Credentials { user: short(record, 4)?, group: short(record, 6)? }, mode: short(record, 12)? },
            Layout::Narrow => Ownership { owner: Credentials { user: word(record, 4)?, group: word(record, 8)? }, mode: short(record, 20)? },
            Layout::Wide | Layout::Padded => Ownership { owner: Credentials { user: word(record, 4)?, group: word(record, 8)? }, mode: word(record, 20)? },
        })
    }

    /// 構造体の先頭へ `ipc_perm` を書く。
    ///
    /// # 契約
    /// - 後: 古い並びに入らない番号は 65534 @test(sake-linux-core ipc::tests::ownership_round_trips_through_every_layout)
    pub fn describe(self, to: &mut [u8], permission: &Permission) {
        let Permission { key, owner, creator, mode } = *permission;
        put(to, 0, &key.to_le_bytes());
        match self {
            Layout::Old => {
                for (at, value) in [(4, owner.user), (6, owner.group), (8, creator.user), (10, creator.group)] {
                    let value = if value > u32::from(u16::MAX) { 65534 } else { sake_num::low_half(value) };
                    put(to, at, &value.to_le_bytes());
                }
                put(to, 12, &mode.to_le_bytes());
            }
            Layout::Narrow | Layout::Wide | Layout::Padded => {
                for (at, value) in [(4, owner.user), (8, owner.group), (12, creator.user), (16, creator.group)] {
                    put(to, at, &value.to_le_bytes());
                }
                put(to, 20, &mode.to_le_bytes());
            }
        }
    }
}

impl Permission {
    /// `IPC_SET` の持ち主と権限にする。
    ///
    /// # 契約
    /// - 前: [`Permission::governs`] が許した @caller
    /// - 拒む: 無い利用者かグループ (-1) は EINVAL
    /// - 後: 持ち主と、権限の下の 9 ビットを替える @test(sake-linux-core ipc::tests::ownership_round_trips_through_every_layout)
    pub fn hand_over(&mut self, to: Ownership) -> Result<(), Errno> {
        if to.owner.user == u32::MAX || to.owner.group == u32::MAX {
            return Err(Errno::Invalid);
        }
        self.mode = u16::try_from(to.mode & 0o777).map_err(|_| Errno::Invalid)?;
        self.owner = to.owner;
        Ok(())
    }
}
