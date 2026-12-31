//! `CoInitializeSecurity` の引数の確かめと、プロセスの安全性の状態。
//!
//! 全て Windows 実機 (guest/comerrs.golden) で測った。
//! - 認証の段は 0 から 6、なりすましの段は 1 から 4。認証の口の数は -1 と 0 だけが口の列 (NULL) と合う。予約の引数は NULL。
//! - 能力の旗は 0x737F の中だけ。0x2 (SECURE_REFS) は段 1 (NONE) と組めず、0x4 (ACCESS_CONTROL) は段 1 とだけ組める。
//!   0x20 と 0x40 (なりすましの隠し方) は一つだけ。
//! - 引数が正しければ、一度目は S_OK で、COM を終えるまで次からは RPC_E_TOO_LATE。引数が正しくなければ、後でも E_INVALIDARG。
//! - 最後のエラーは、COM の初期化ごとの一回目の呼び出しと、口の数 0 の成功で 0、0x8 (APPID) の成功で ERROR_MOD_NOT_FOUND。

use sake_save::Save;
use sake_winapi::args::{Number, Psd};
use sake_winapi::portable::AuthServicesAt;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer as Told, Halt};

use crate::cases::Ole32Case;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// S_OK。
pub const S_OK: u32 = 0;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// RPC_E_TOO_LATE。
pub const TOO_LATE: u32 = 0x8001_0119;
/// ERROR_SUCCESS。
const ERROR_SUCCESS: u32 = 0;
/// ERROR_MOD_NOT_FOUND。
const ERROR_MOD_NOT_FOUND: u32 = 126;
/// 知られた能力の旗。
const CAPABILITIES: u32 = 0x737F;
/// RPC_C_AUTHN_LEVEL_NONE。
const LEVEL_NONE: u32 = 1;
/// EOAC_SECURE_REFS。
const SECURE_REFS: u32 = 0x2;
/// EOAC_ACCESS_CONTROL。
const ACCESS_CONTROL: u32 = 0x4;
/// EOAC_APPID。
const APPID: u32 = 0x8;
/// EOAC_STATIC_CLOAKING と EOAC_DYNAMIC_CLOAKING。
const CLOAKING: u32 = 0x60;

/// 確かめる引数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// 認証の口の数。
    pub count: i32,
    /// 認証の段。
    pub level: u32,
    /// なりすましの段。
    pub impersonation: u32,
    /// 能力の旗。
    pub capabilities: u32,
    /// 予約の引数のどれかが NULL でない。
    pub reserved: bool,
}

impl Request {
    /// 引数が受け付けられるか。
    ///
    /// # 契約
    /// - 後: 冒頭の条件を全て満たせば真 @kani(security_valid) @test(sake::guests comerrs::the_default_host_matches_windows)
    #[must_use]
    pub const fn valid(self) -> bool {
        let level = self.level;
        !self.reserved
            && level <= 6
            && self.impersonation >= 1
            && self.impersonation <= 4
            && (self.count == -1 || self.count == 0)
            && self.capabilities & !CAPABILITIES == 0
            && !(self.capabilities & SECURE_REFS != 0 && level == LEVEL_NONE)
            && !(self.capabilities & ACCESS_CONTROL != 0 && level != LEVEL_NONE)
            && self.capabilities & CLOAKING != CLOAKING
    }
}

/// 一回の呼び出しの答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    /// HRESULT。
    pub result: u32,
    /// 変える最後のエラー (`None` は変えない)。
    pub last_error: Option<u32>,
}

/// プロセスの安全性の状態。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Save)]
pub struct Security {
    /// COM の初期化の後で呼ばれた。
    asked: bool,
    /// 安全性を決めた。
    set: bool,
}

impl Security {
    /// COM を初期化した呼び出し元の一回を受ける。
    ///
    /// # 契約
    /// - 後: 引数が正しくなければ E_INVALIDARG、決めた後は RPC_E_TOO_LATE、他は決めて S_OK。最後のエラーは冒頭の条件 @kani(security_answer) @test(sake::guests comerrs::the_default_host_matches_windows)
    pub const fn initialize(&mut self, request: Request) -> Answer {
        let first = !self.asked;
        self.asked = true;
        let result = if !request.valid() {
            E_INVALIDARG
        } else if self.set {
            TOO_LATE
        } else {
            self.set = true;
            S_OK
        };
        let last_error = if result == S_OK && request.capabilities & APPID != 0 {
            Some(ERROR_MOD_NOT_FOUND)
        } else if first || (result == S_OK && request.count == 0) {
            Some(ERROR_SUCCESS)
        } else {
            None
        };
        Answer { result, last_error }
    }

    /// 最後の CoUninitialize で、次の初期化のために始めの状態へ戻す。
    ///
    /// # 契約
    /// - 後: 作りたての状態 @kani(security_answer)
    pub const fn end(&mut self) {
        self.asked = false;
        self.set = false;
    }
}

/// CO_E_NOTINITIALIZED。
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;

/// `CoInitializeSecurity` が借りる状態。
#[derive(Debug)]
pub struct Securing<'a> {
    /// プロセスの安全性の状態。
    pub security: &'a mut Security,
    /// 呼んだスレッドが COM を初期化している。
    pub initialized: bool,
}

/// `CoInitializeSecurity(記述子, 口の数, 口の列, 予約, 認証の段, なりすましの段, 認証の列, 能力, 予約)`。
///
/// # 契約
/// - 拒む: NULL でない記述子、口の数が 0 より大きく口の列がある呼び出しは `Unsupported`
/// - 後: COM を初期化していなければ CO_E_NOTINITIALIZED (最後のエラーは変えない)。他は [`Security::initialize`] の答え @test(sake::guests comerrs::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn co_initialize_security(state: Securing<'_>, (descriptor, count, services, reserved, level, impersonation, _list, capabilities, reserved_last): (Psd, Number, AuthServicesAt, Va, Number, Number, Va, Number, Va)) -> Result<Told, Halt> {
    if !state.initialized {
        return Ok(Told::new(CO_E_NOTINITIALIZED));
    }
    if descriptor.0 != 0 {
        return Err(Halt::Refused(Ole32Case::SecurityDescriptor.into()));
    }
    let count = count.0.cast_signed();
    if count > 0 && services.at().get() != 0 {
        return Err(Halt::Refused(Ole32Case::SecurityServices.into()));
    }
    let request = Request { count, level: level.0, impersonation: impersonation.0, capabilities: capabilities.0, reserved: reserved.get() != 0 || reserved_last.get() != 0 };
    let answer = state.security.initialize(request);
    Ok(match answer.last_error {
        None => Told::new(answer.result),
        Some(ERROR_SUCCESS) => Told::fail(WinError::SUCCESS, answer.result),
        Some(_) => Told::fail(WinError::MOD_NOT_FOUND, answer.result),
    })
}
