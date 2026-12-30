//! Win32 のエラーコードと、例外・待機の番号。

mod buffer;
mod numbers;
mod security;
pub mod status;
mod system;
#[cfg(test)]
mod tests;
mod window;
mod winsock;

pub use numbers::*;

use sake_save::Save;

/// カーネルがゲストのバッファをどちらへ使ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// カーネルが書く受け取り先 (ReadFile・VirtualQuery)。
    Out,
    /// カーネルが読む渡し元 (WriteFile)。
    In,
    /// カーネルを呼ばずに自分で触れて、例外を最後のエラーに変える関数の番地 (AddAtomA の名前・GetAtomNameW の入れ物、
    /// guest/rawptr.golden)。
    Caught,
}

/// Win32 のエラーコード (`GetLastError` の値)。
///
/// 数から作るのは [`WinError::code`] だけで、ERROR_NOACCESS・ERROR_INVALID_USER_BUFFER・STATUS_GUARD_PAGE_VIOLATION は
/// コンパイルできない: 触れられなかったバッファの値は、向きと、見張りのページかどうかで変わる ([`WinError::of_buffer`]、guest/guard.golden の
/// api_out.error)。
///
/// ```
/// use sake_winapi::error::WinError;
/// assert_eq!(WinError::code::<87>(), WinError::INVALID_PARAMETER);
/// ```
///
/// ```compile_fail,E0080
/// let _ = sake_winapi::error::WinError::code::<998>();
/// ```
///
/// ```compile_fail,E0080
/// let _ = sake_winapi::error::WinError::code::<1784>();
/// ```
///
/// ```compile_fail,E0080
/// let _ = sake_winapi::error::WinError::code::<0x8000_0001>();
/// ```
///
/// ```compile_fail,E0423
/// let _ = sake_winapi::error::WinError(998);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct WinError(u32);

impl WinError {
    /// 番号 `CODE` のエラー。
    ///
    /// # 契約
    /// - 後: 番号が `CODE`。ERROR_NOACCESS・ERROR_INVALID_USER_BUFFER・STATUS_GUARD_PAGE_VIOLATION はコンパイルできない @test(codes_keep_their_number)
    #[must_use]
    pub const fn code<const CODE: u32>() -> WinError {
        const { assert!(CODE != WinError::NOACCESS.0 && CODE != WinError::INVALID_USER_BUFFER.0 && CODE != WinError::GUARD_PAGE_VIOLATION.0) };
        WinError(CODE)
    }

    /// 任意の番号 (証明が全ての番号を渡すときだけ)。
    #[cfg(kani)]
    pub const fn any(code: u32) -> WinError {
        WinError(code)
    }

    /// 番号 (`GetLastError` がゲストへ返す値)。
    ///
    /// # 契約
    /// - 後: 作ったときの番号 @test(codes_keep_their_number)
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }
}
