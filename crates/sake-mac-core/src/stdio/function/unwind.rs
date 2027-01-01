//! `_Unwind_*` のホストの呼び出し。

/// `_Unwind_*` の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unwind {
    /// `_Unwind_RaiseException` の始まり。
    Raise,
    /// `_Unwind_Resume` の始まり。
    Resume,
    /// `_Unwind_Backtrace` の始まり。
    Backtrace,
    /// `_Unwind_DeleteException` の始まり。
    Delete,
    /// 呼んだ personality や後始末が戻った。
    Answered,
    /// `_Unwind_GetGR`
    GetGr,
    /// `_Unwind_SetGR`
    SetGr,
    /// `_Unwind_GetIP`
    GetIp,
    /// `_Unwind_GetIPInfo`
    GetIpInfo,
    /// `_Unwind_SetIP`
    SetIp,
    /// `_Unwind_GetCFA`
    GetCfa,
    /// `_Unwind_GetRegionStart`
    GetRegionStart,
    /// `_Unwind_GetLanguageSpecificData`
    GetLsda,
    /// `_Unwind_GetTextRelBase` と `_Unwind_GetDataRelBase`
    RelativeBase,
}
