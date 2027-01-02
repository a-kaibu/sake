//! WOW64 のファイルの置き換え (`Wow64DisableWow64FsRedirection`・`Wow64RevertWow64FsRedirection`・
//! `Wow64EnableWow64FsRedirection`)。
//!
//! sake のファイルの木は System32 を置き換えないので、止めたかどうかの覚えだけがスレッドごとにある
//! (guest/miscq.golden の disable)。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_ordered::BTreeSet;
use sake_winapi::args::{Bool32, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::word::{FALSE, TRUE};

/// 置き換えの関数の触る所。
pub struct Redirecting<'a> {
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 置き換えを止めたスレッド。
    pub off: &'a mut BTreeSet<ThreadId>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

impl Redirecting<'_> {
    fn choose(&mut self, off: bool) {
        if off {
            self.off.insert(self.thread);
        } else {
            self.off.remove(&self.thread);
        }
    }
}

/// `Wow64DisableWow64FsRedirection(前の状態の出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先はアクセス違反
/// - 後: NULL なら FALSE と ERROR_NOACCESS で何も変えない。他は前に止めていたか (1 か 0) を書いて止め、TRUE @test(redirection_is_kept_per_thread) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn disable_redirection(mut state: Redirecting<'_>, (old,): (Va,)) -> Result<Answer, Halt> {
    if old.get() == 0 {
        return Ok(Answer::fail(WinError::NULL_OUTPUT, FALSE));
    }
    let before = u32::from(state.off.contains(&state.thread));
    state.guest.write(old, &before.to_le_bytes())?;
    state.choose(true);
    Ok(Answer::new(TRUE))
}

/// `Wow64RevertWow64FsRedirection(前の状態)`。
///
/// # 契約
/// - 後: 前の状態 (0 でなければ止めていた) に戻して TRUE @test(redirection_is_kept_per_thread) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 無い。
pub fn revert_redirection(mut state: Redirecting<'_>, (old,): (Number,)) -> Result<Answer, Halt> {
    state.choose(old.0 != 0);
    Ok(Answer::new(TRUE))
}

/// `Wow64EnableWow64FsRedirection(使うか)`。
///
/// # 契約
/// - 後: 使わないなら止め、使うなら戻して TRUE @test(redirection_is_kept_per_thread) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 無い。
pub fn enable_redirection(mut state: Redirecting<'_>, (enable,): (Bool32,)) -> Result<Answer, Halt> {
    state.choose(enable.0 == 0);
    Ok(Answer::new(TRUE))
}
