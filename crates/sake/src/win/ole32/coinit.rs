//! COM の初期化の回数と、作った GUID の番号。関数は `sake-ole32` の `coinit`。

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use crate::win::Windows;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// スレッドのアパートメントの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Apartment {
    /// 一本のスレッド (COINIT_APARTMENTTHREADED・RO_INIT_SINGLETHREADED)。
    #[save(1)]
    Single,
    /// 複数のスレッド (COINIT_MULTITHREADED・RO_INIT_MULTITHREADED)。
    #[save(2)]
    Multi,
}

/// 初期化してあるスレッドの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Entered {
    /// 初めての初期化が決めた種類。
    #[save(1)]
    pub apartment: Apartment,
    /// 初期化の回数 (解放の分を引いた数)。
    #[save(2)]
    pub count: core::num::NonZeroU32,
}

/// スレッドごとの COM の初期化の種類と回数。
#[derive(Debug, Default, Save)]
pub struct Com {
    /// 初期化してあるスレッド。
    #[save(1)]
    pub entered: BTreeMap<ThreadId, Entered>,
    /// スレッドごとの OLE の初期化の回数。
    #[save(2)]
    pub ole: BTreeMap<ThreadId, u32>,
    /// 作った GUID の数。
    #[save(3)]
    pub guids: u64,
    /// CoCreateInstance を呼んだことがあるか。
    #[save(4)]
    pub activated: bool,
    /// oleaut32 が読み込まれている間に、スレッドの最後の CoUninitialize をしたことがあるか。
    #[save(5)]
    pub automated: bool,
}

impl Com {
    /// スレッド `thread` が COM を初期化しているか。
    ///
    /// # 契約
    /// - 後: CoInitialize の回数が 0 でなければ真 @test(sake::guests comboedit::the_default_host_matches_windows)
    #[must_use]
    pub fn initialized(&self, thread: ThreadId) -> bool {
        self.entered.contains_key(&thread)
    }

    /// スレッド `thread` の COM の初期化の回数。
    ///
    /// # 契約
    /// - 後: 初期化していなければ 0、他はその回数 @test(sake::guests oleinit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 回数は u32 の全ての値をとる
    #[must_use]
    pub fn count(&self, thread: ThreadId) -> u32 {
        self.entered.get(&thread).map(|entered| entered.count.get()).absent(Absent::NotFound, 0)
    }

    /// 次の版 4 の GUID (CoCreateGuid と、rpcrt4 の UuidCreate)。
    ///
    /// # 契約
    /// - 後: 通し番号の [`guid`] を返し、番号を一つ進める @test(sake::guests krkrmisc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (回る)
    #[flux_rs::spec(fn(&mut Self) -> [u8; 16])]
    pub fn next_guid(&mut self) -> [u8; 16] {
        let bytes = guid(self.guids);
        self.guids = self.guids.wrapping_add(1);
        bytes
    }

    /// CoCreateInstance を呼んだと覚え、プロセスで最初の呼び出しだったかを返す。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しだけ真 @test(sake::guests comdsound::the_default_host_matches_windows)
    /// - 変える: self
    pub const fn first_activation(&mut self) -> bool {
        !core::mem::replace(&mut self.activated, true)
    }

    /// スレッドの最後の CoUninitialize が残す最後のエラー。`present` は、サーバを降ろした後に oleaut32 が読み込まれているか。
    ///
    /// # 契約
    /// - 後: 一度でも `present` で呼ばれていれば 0、いなければ ERROR_MOD_NOT_FOUND @test(sake::guests comlast::the_default_host_matches_windows) @test(sake::guests coinit::the_default_host_matches_windows)
    /// - 変える: self
    pub const fn uninitialized_error(&mut self, present: bool) -> WinError {
        self.automated |= present;
        if self.automated { WinError::SUCCESS } else { WinError::MOD_NOT_FOUND }
    }
}

/// ole32 の外の DLL (combase・rpcrt4) が使う、プロセスの COM の状態の口。
impl Windows {
    /// スレッド `thread` が COM を初期化しているか ([`Com::initialized`])。
    ///
    /// # 契約
    /// - 後: CoInitialize の回数が 0 でなければ真 @test(sake::guests winrtinit::the_default_host_matches_windows)
    #[must_use]
    pub fn com_initialized(&self, thread: ThreadId) -> bool {
        self.own.ole32.co_init.initialized(thread)
    }

    /// 次の版 4 の GUID ([`Com::next_guid`])。
    ///
    /// # 契約
    /// - 後: まだ渡していない GUID @test(sake::guests uuid::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (回る)
    #[flux_rs::spec(fn(&mut Self) -> [u8; 16])]
    pub fn next_guid(&mut self) -> [u8; 16] {
        self.own.ole32.co_init.next_guid()
    }
}

/// SplitMix64 の一段。
///
/// # 契約
/// - 後: `state` を黄金比の定数だけ進めた値を混ぜた 64 ビット (異なる `state` は異なる値) @test(guids_are_version_4_and_differ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn mix(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 通し番号 `serial` の GUID の 16 バイト。
///
/// # 契約
/// - 後: 番号を混ぜた 128 ビットの、Data3 の上位 4 ビットを版 4、Data4[0] の上位 2 ビットを変種 0b10 にしたもの (番号ごとに違う) @kani(ole_guid_version) @test(guids_are_version_4_and_differ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub fn guid(serial: u64) -> [u8; 16] {
    let low = mix(serial.wrapping_mul(2));
    let high = mix(serial.wrapping_mul(2).wrapping_add(1));
    let mut bytes = [0u8; 16];
    let (first, second) = bytes.split_at_mut(8);
    first.copy_from_slice(&low.to_le_bytes());
    second.copy_from_slice(&high.to_le_bytes());
    if let Some(version) = bytes.get_mut(7) {
        *version = (*version & 0x0F) | 0x40;
    }
    if let Some(variant) = bytes.get_mut(8) {
        *variant = (*variant & 0x3F) | 0x80;
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::guid;

    #[test]
    fn guids_are_version_4_and_differ() {
        let mut seen = sake_ordered::BTreeSet::new();
        for serial in 0..1000 {
            let bytes = guid(serial);
            assert_eq!(bytes[7] >> 4, 4);
            assert_eq!(bytes[8] >> 6, 2);
            assert!(seen.insert(bytes));
        }
    }
}
