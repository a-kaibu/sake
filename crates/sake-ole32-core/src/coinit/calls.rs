//! COM の初期化 (ole32 の `CoInitialize`・`CoInitializeEx`・`CoUninitialize`、combase の `RoInitialize`・`RoUninitialize`) と GUID の生成 (`CoCreateGuid`、処理は [`crate::serial`])。
//!
//! 全て Windows 実機 (guest/coinit.golden) で測った。スレッドごとに初期化の回数を数える。
//! - CoInitialize(NULL): 初めて (回数 0) なら S_OK で最後のエラーを 0 にする。二度目からは S_FALSE で最後のエラーを変えない。
//! - 予約の引数が NULL でなければ E_INVALIDARG で最後のエラーを 0 にする (初期化した後で測った)。
//! - CoUninitialize: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND (サーバを降ろした後も
//!   oleaut32 が読み込まれているか、読み込まれている間に終わらせたことがあれば 0、guest/wicloaded.golden・guest/comlast.golden) にする。他の回と、初期化していないスレッドの呼び出しは最後のエラーを変えない。
//! - OleInitialize(NULL) と OleUninitialize (guest/oleinit.golden): COM の初期化の回数を CoInitialize と同じく足し引きし
//!   (答えと最後のエラーも同じ: 初めては S_OK と 0、二度目からは S_FALSE で変えない、最後の一回の解放は ERROR_MOD_NOT_FOUND)、
//!   OLE の初期化の回数を別に数える。OLE の初期化の後の CoInitialize は S_FALSE。OLE の回数が 0 で COM も初期化していない
//!   スレッドの OleUninitialize は何もしない。
//! - CoInitializeEx と RoInitialize (guest/winrtinit.golden): 同じ回数を数え、初めての呼び出しがスレッドのアパートメントの種類
//!   (一本・複数) を決める。同じ種類で重ねれば S_FALSE、違う種類は RPC_E_CHANGED_MODE で回数を足さない (どちらも最後の
//!   エラーは変えない)。CoInitialize(NULL) は一本。最後の一回を放すと種類も忘れる。
//! - CoCreateGuid (guest/krkrmisc.golden): 版 4 (乱数) と RFC 4122 の変種の GUID を書いて S_OK、呼ぶごとに違う値。
//!   NULL は E_INVALIDARG。どちらも最後のエラーは変えない。sake は記録と再生で同じ実行になるように、プロセスの中の
//!   通し番号を SplitMix64 で混ぜた値を使う (実機の GUID は実行ごとに違うが、ゲストは値の中身に頼れない)。

//! - RoInitialize の種類は RO_INIT_SINGLETHREADED (0) と RO_INIT_MULTITHREADED (1) で、他は初期化していないスレッドで
//!   E_INVALIDARG (最後のエラーは 0)。

use sake_kernel32_core::ledger::deeds::{Deed, Deeds};
use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Apartment, Com, InitStep, init_step};
use crate::cases::Ole32Case;
use crate::errinfo::Errors;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// RPC_E_CHANGED_MODE (違う種類のアパートメントで初期化してある)。
const RPC_E_CHANGED_MODE: u32 = 0x8001_0106;

/// アパートメントに初めて入ると、Windows は関わる DLL を読み込む。その覚え。
pub trait Companions {
    /// 種類 `apartment` のアパートメントに初めて入った。
    fn entered(&mut self, apartment: Apartment);

    /// どの DLL が読み込まれるか測っていないことをした。
    fn unmeasured(&mut self);
}

impl Companions for Deeds {
    fn entered(&mut self, apartment: Apartment) {
        self.mark(match apartment {
            Apartment::Single => Deed::SingleApartment,
            Apartment::Multi => Deed::MultiApartment,
        });
    }

    fn unmeasured(&mut self) {
        self.mark(Deed::Unmeasured);
    }
}

/// 初期化の関数が借りる状態。
pub struct Entering<'a> {
    /// スレッドごとの初期化の回数。
    pub com: &'a mut Com,
    /// スレッドごとのエラーの情報。
    pub errors: &'a mut Errors,
    /// プロセスで OleInitialize を呼んだことがあるか。
    pub ole_used: &'a mut bool,
    /// 読み込まれる DLL の覚え。
    pub companions: &'a mut dyn Companions,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 扱わない使い方で止まる。
fn refused(case: Ole32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 呼んだスレッドを種類 `wanted` のアパートメントで初期化する。初めてなら種類を決めて S_OK と最後のエラー 0、同じ種類の二度目からは
/// S_FALSE、違う種類は回数を足さずに RPC_E_CHANGED_MODE (どちらも最後のエラーは変えない)。
fn initialize(state: &mut Entering<'_>, wanted: Apartment) -> Result<Answer, Halt> {
    match init_step(state.com.entered.get(&state.thread).copied(), wanted) {
        InitStep::First(entered) => {
            state.com.entered.insert(state.thread, entered);
            state.companions.entered(wanted);
            state.errors.touch(state.thread);
            Ok(Answer::fail(WinError::SUCCESS, S_OK))
        }
        InitStep::Again(entered) => {
            state.com.entered.insert(state.thread, entered);
            Ok(Answer::new(S_FALSE))
        }
        InitStep::Changed => Ok(Answer::new(RPC_E_CHANGED_MODE)),
        InitStep::Exhausted => Err(refused(Ole32Case::InitCountExhausted)),
    }
}

/// 一本のアパートメントの初期化 (CoInitialize(NULL) と OleInitialize(NULL))。複数のスレッドのアパートメントのスレッドは
/// 測っていない。
fn initialize_single(state: &mut Entering<'_>) -> Result<Answer, Halt> {
    if state.com.entered.get(&state.thread).is_some_and(|entered| entered.apartment == Apartment::Multi) {
        return Err(refused(Ole32Case::SingleOnMultiThread));
    }
    initialize(state, Apartment::Single)
}

/// `CoInitialize(予約)`。
///
/// # Errors
///
/// 初期化していないスレッドへの NULL でない予約の引数、複数のスレッドのアパートメントのスレッドと、尽きた回数は扱わない。
pub fn co_initialize(mut state: Entering<'_>, (reserved,): (Va,)) -> Result<Answer, Halt> {
    if reserved.get() == 0 {
        return initialize_single(&mut state);
    }
    if !state.com.initialized(state.thread) {
        return Err(refused(Ole32Case::ReservedOnUninitializedThread));
    }
    Ok(Answer::fail(WinError::SUCCESS, E_INVALIDARG))
}

/// CoInitializeEx の旗の、アパートメントの種類。
///
/// # 契約
/// - 拒む: 測った旗 (0・COINIT_APARTMENTTHREADED・それと COINIT_DISABLE_OLE1DDE) の他は None
/// - 後: 0 は複数、他は一本 @kani(apartment_rules)
const fn apartment_of(flags: u32) -> Option<Apartment> {
    match flags {
        0 => Some(Apartment::Multi),
        2 | 6 => Some(Apartment::Single),
        _ => None,
    }
}

/// `CoInitializeEx(予約, 旗)`。
///
/// # Errors
///
/// NULL でない予約の引数、測っていない旗と、尽きた回数は扱わない。
pub fn co_initialize_ex(mut state: Entering<'_>, (reserved, flags): (Va, Flags)) -> Result<Answer, Halt> {
    if reserved.get() != 0 {
        return Err(refused(Ole32Case::ReservedGivenToEx));
    }
    let wanted = apartment_of(flags.0).ok_or(refused(Ole32Case::OtherInitFlags))?;
    initialize(&mut state, wanted)
}

/// `OleInitialize(予約)`。COM の回数を CoInitialize(NULL) と同じく足して同じ答えを返し、OLE の回数を一つ足す。
///
/// # Errors
///
/// NULL でない予約の引数、複数のスレッドのアパートメントのスレッドと、尽きた回数は扱わない。
pub fn ole_initialize(mut state: Entering<'_>, (reserved,): (Va,)) -> Result<Answer, Halt> {
    if reserved.get() != 0 {
        return Err(refused(Ole32Case::OleReservedArg));
    }
    let count = state.com.ole.get(&state.thread).copied().absent(Absent::NotFound, 0);
    let next = count.checked_add(1).ok_or(refused(Ole32Case::InitCountExhausted))?;
    let answer = initialize_single(&mut state)?;
    state.com.ole.insert(state.thread, next);
    *state.ole_used = true;
    Ok(answer)
}

/// RO_INIT_TYPE の `kind` の、アパートメントの種類。
///
/// # 契約
/// - 拒む: RO_INIT_SINGLETHREADED と RO_INIT_MULTITHREADED の他は None
/// - 後: 0 は一本、1 は複数 @kani(runtime_kinds)
const fn runtime_apartment(kind: u32) -> Option<Apartment> {
    match kind {
        0 => Some(Apartment::Single),
        1 => Some(Apartment::Multi),
        _ => None,
    }
}

/// `RoInitialize(種類)` (combase)。CoInitializeEx と同じ回数と種類を使う。
///
/// # Errors
///
/// 初期化してあるスレッドへの他の種類と、尽きた回数は扱わない。
pub fn ro_initialize(mut state: Entering<'_>, (kind,): (Flags,)) -> Result<Answer, Halt> {
    match runtime_apartment(kind.0) {
        Some(wanted) => initialize(&mut state, wanted),
        None if state.com.initialized(state.thread) => Err(refused(Ole32Case::BadKindOnInitializedThread)),
        None => Ok(Answer::fail(WinError::SUCCESS, E_INVALIDARG)),
    }
}
