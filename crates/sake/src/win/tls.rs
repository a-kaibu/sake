//! TLS の関数と DllMain を呼ぶ約束: 渡す理由と、関数の表の上限。

/// TLS の関数の表の長さの上限 (0 で終わらなければ止める)。
pub const MAX_TLS_CALLBACKS: u32 = 256;

/// TLS の関数に渡す理由 (DLL_PROCESS_DETACH・DLL_PROCESS_ATTACH・DLL_THREAD_ATTACH・DLL_THREAD_DETACH)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TlsReason {
    /// DLL_PROCESS_DETACH (0)。
    ProcessDetach,
    /// DLL_PROCESS_ATTACH (1)。
    ProcessAttach,
    /// DLL_THREAD_ATTACH (2)。
    ThreadAttach,
    /// DLL_THREAD_DETACH (3)。
    ThreadDetach,
}

impl TlsReason {
    /// 関数に渡す値。
    ///
    /// # 契約
    /// - 後: TLS の関数と DllMain に渡す理由の値 (DLL_PROCESS_DETACH 0 から DLL_THREAD_DETACH 3)
    ///
    /// 篩型で絞らない: 番号はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn value(self) -> u32 {
        match self {
            TlsReason::ProcessDetach => 0,
            TlsReason::ProcessAttach => 1,
            TlsReason::ThreadAttach => 2,
            TlsReason::ThreadDetach => 3,
        }
    }
}
