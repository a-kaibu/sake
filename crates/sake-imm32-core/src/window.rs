//! 処理の関数の借りる状態。

#[cfg(test)]
pub(crate) mod fake;

use kome::ThreadId;
use sake_kernel32_core::codepage::CodePage;
use sake_user32_core::imedesk::Desk;
use sake_winapi::guest::Guest;

use crate::context::Contexts;

/// imm32 の関数の借りる状態。
pub struct Imm<'a> {
    /// 入力文脈。
    pub contexts: &'a mut Contexts,
    /// user32 の状態。
    pub desk: &'a mut dyn Desk,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ゲストから見える ANSI コードページ。
    pub page: CodePage,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}
