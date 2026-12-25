//! TLS の関数と DllMain を呼ぶ約束: 渡す理由と、関数の表の上限。

use sake_save::Save;

/// TLS の関数の表の長さの上限 (0 で終わらなければ止める)。
pub const MAX_TLS_CALLBACKS: u32 = 256;

/// TLS の関数に渡す理由 (DLL_PROCESS_DETACH・DLL_PROCESS_ATTACH・DLL_THREAD_ATTACH・DLL_THREAD_DETACH)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum TlsReason {
    /// DLL_PROCESS_DETACH (0)。
    #[save(1)]
    ProcessDetach,
    /// DLL_PROCESS_ATTACH (1)。
    #[save(2)]
    ProcessAttach,
    /// DLL_THREAD_ATTACH (2)。
    #[save(3)]
    ThreadAttach,
    /// DLL_THREAD_DETACH (3)。
    #[save(4)]
    ThreadDetach,
}

impl TlsReason {
    /// 関数に渡す値。
    pub(super) const fn value(self) -> u32 {
        match self {
            TlsReason::ProcessDetach => 0,
            TlsReason::ProcessAttach => 1,
            TlsReason::ThreadAttach => 2,
            TlsReason::ThreadDetach => 3,
        }
    }
}
