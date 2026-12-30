//! 文字列を読む処理が借りるもの。

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;

/// ゲストのメモリと、プロセスの ANSI コードページ。
pub struct Texts<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プロセスの ANSI コードページ。
    pub code_page: CodePage,
}
