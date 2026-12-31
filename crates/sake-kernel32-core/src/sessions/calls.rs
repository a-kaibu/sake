//! `ProcessIdToSessionId`・`WTSGetActiveConsoleSessionId`。

#[cfg(test)]
mod tests;

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::args::ProcessNumber;

use super::{CONSOLE, REGISTRY_PROCESS, SERVICES, SYSTEM_PROCESS};
use crate::word::{FALSE, TRUE};

/// 利用者のプロセスの番号の一覧。
pub struct Processes<'a>(pub &'a [u32]);

impl Processes<'_> {
    /// 番号 `id` のプロセスのセッション。番号の下位 2 ビットは見ない。
    ///
    /// # 契約
    /// - 後: `System` と `Registry` は 0、一覧にあるものは 1、他 (番号 0 を含む) は無い @kani(session_of_processes)
    #[must_use]
    pub fn session_of(&self, id: u32) -> Option<u32> {
        match id & !3 {
            0 => None,
            SYSTEM_PROCESS | REGISTRY_PROCESS => Some(SERVICES),
            id => self.0.contains(&id).then_some(CONSOLE),
        }
    }
}

/// セッションの問いの触る所。
pub trait Running {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// 動いているプロセスの番号。
    fn running(&self) -> Vec<u32>;
}

/// `ProcessIdToSessionId(プロセス番号, セッションの書き先)`。
///
/// # 契約
/// - 後: [`Processes::session_of`] のセッションを書いて TRUE。無い番号と NULL の書き先は FALSE と ERROR_INVALID_PARAMETER @test(known_processes_get_their_session) @test(sake::guests wtsquery::the_default_host_matches_windows)
///
/// # Errors
/// 書けない書き先。
pub fn process_id_to_session_id(state: &mut dyn Running, (id, out): (ProcessNumber, Va)) -> Result<Answer, Halt> {
    let running = state.running();
    let Some(session) = Processes(&running).session_of(id.0).filter(|_| out.get() != 0) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    state.guest().write(out, &session.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `WTSGetActiveConsoleSessionId()`。
///
/// # Errors
/// 無し。
pub const fn wts_get_active_console_session_id(_: Guest<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(CONSOLE))
}
