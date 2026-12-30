//! COM の初期化の種類と回数、作った GUID の番号。測った決まりは [`calls`]。

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;

use crate::cases::Ole32Case;
use crate::serial::guid;

pub mod calls;
pub mod leave;
#[cfg(kani)]
mod proofs;

/// スレッドのアパートメントの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Apartment {
    /// 一本のスレッド (COINIT_APARTMENTTHREADED・RO_INIT_SINGLETHREADED)。
    Single,
    /// 複数のスレッド (COINIT_MULTITHREADED・RO_INIT_MULTITHREADED)。
    Multi,
}

/// 初期化してあるスレッドの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Entered {
    /// 初めての初期化が決めた種類。
    pub apartment: Apartment,
    /// 初期化の回数 (解放の分を引いた数)。
    pub count: core::num::NonZeroU32,
}

/// スレッドごとの COM の初期化の種類と回数。
#[derive(Debug, Default, Save)]
pub struct Com {
    /// 初期化してあるスレッド。
    pub entered: BTreeMap<ThreadId, Entered>,
    /// スレッドごとの OLE の初期化の回数。
    pub ole: BTreeMap<ThreadId, u32>,
    /// 作った GUID の数。
    pub guids: u64,
    /// CoCreateInstance を呼んだことがあるか。
    pub activated: bool,
    /// oleaut32 が読み込まれている間に、スレッドの最後の CoUninitialize をしたことがあるか。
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

    /// 複数のスレッドのアパートメントに入っているスレッドがあるか。
    #[must_use]
    pub fn has_multi(&self) -> bool {
        self.entered.values().any(|entered| entered.apartment == Apartment::Multi)
    }

    /// スレッド `thread` の COM の初期化の回数。
    ///
    /// # 契約
    /// - 後: 初期化していなければ 0、他はその回数 @test(sake::guests oleinit::the_default_host_matches_windows)
    #[must_use]
    pub fn count(&self, thread: ThreadId) -> u32 {
        self.entered.get(&thread).map(|entered| entered.count.get()).absent(Absent::NotFound, 0)
    }

    /// 次の版 4 の GUID (CoCreateGuid と、rpcrt4 の UuidCreate)。
    ///
    /// # 契約
    /// - 後: 通し番号の GUID (`crate::serial::guid`) を返し、番号を一つ進める @test(sake::guests krkrmisc::the_default_host_matches_windows)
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
    pub const fn first_activation(&mut self) -> bool {
        !core::mem::replace(&mut self.activated, true)
    }

    /// スレッドの最後の CoUninitialize が残す最後のエラー。`present` は、サーバを降ろした後に oleaut32 が読み込まれているか。
    ///
    /// # 契約
    /// - 後: 一度でも `present` で呼ばれていれば 0、いなければ ERROR_MOD_NOT_FOUND @test(sake::guests comlast::the_default_host_matches_windows) @test(sake::guests coinit::the_default_host_matches_windows)
    pub const fn uninitialized_error(&mut self, present: bool) -> WinError {
        self.automated |= present;
        if self.automated { WinError::SUCCESS } else { WinError::MOD_NOT_FOUND }
    }
}

/// 初期化の一段の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InitStep {
    /// 初めての初期化。
    First(Entered),
    /// 同じ種類で重ねた。
    Again(Entered),
    /// 違う種類で初期化してある (何も変えない)。
    Changed,
    /// 回数が尽きた (何も変えない)。
    Exhausted,
}

/// 状態 `now` のスレッドを種類 `wanted` で初期化した結果。
///
/// # 契約
/// - 後: 初期化していなければ種類 `wanted` で回数 1 の `First`、同じ種類なら種類を保って回数を一つ足した `Again` (尽きていれば `Exhausted`)、違う種類なら `Changed` @kani(init_step_rule)
pub(crate) const fn init_step(now: Option<Entered>, wanted: Apartment) -> InitStep {
    let Some(entered) = now else { return InitStep::First(Entered { apartment: wanted, count: core::num::NonZeroU32::MIN }) };
    match (entered.apartment, wanted) {
        (Apartment::Single, Apartment::Single) | (Apartment::Multi, Apartment::Multi) => match entered.count.checked_add(1) {
            Some(count) => InitStep::Again(Entered { apartment: entered.apartment, count }),
            None => InitStep::Exhausted,
        },
        (Apartment::Single, Apartment::Multi) | (Apartment::Multi, Apartment::Single) => InitStep::Changed,
    }
}

/// 状態 `now` のスレッドを一回解放した後の状態。
///
/// # 契約
/// - 拒む: 最後の一回なら None
/// - 後: 最後の一回 (回数 1) なら None、他は種類を保って回数を一つ減らした状態 @kani(release_step_rule)
#[must_use]
pub const fn release_step(now: Entered) -> Option<Entered> {
    match core::num::NonZeroU32::new(now.count.get().saturating_sub(1)) {
        Some(count) => Some(Entered { apartment: now.apartment, count }),
        None => None,
    }
}

/// OleUninitialize がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OleRelease {
    /// OLE の回数を一つ減らし、COM の回数も一つ減らす。
    Release,
    /// OLE も COM も初期化していない: 何もしない。
    Nothing,
}

/// スレッドの初期化の回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// OLE の回数。
    pub ole: u32,
    /// COM の回数。
    pub com: u32,
}

/// 回数 `counts` のスレッドの OleUninitialize。
///
/// # 契約
/// - 拒む: OLE の回数が 0 で COM を初期化しているスレッドは `OleUninitializeWithoutOle` (測っていない)
/// - 後: OLE の回数があれば `Release`、どちらも 0 なら `Nothing` @kani(ole_release_rule)
pub const fn ole_release(counts: Counts) -> Result<OleRelease, Ole32Case> {
    match (counts.ole, counts.com) {
        (0, 0) => Ok(OleRelease::Nothing),
        (0, _) => Err(Ole32Case::OleUninitializeWithoutOle),
        _ => Ok(OleRelease::Release),
    }
}
