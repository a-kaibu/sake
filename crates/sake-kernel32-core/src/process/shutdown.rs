//! 終了の順番 (kernel32 の `SetProcessShutdownParameters`・`GetProcessShutdownParameters`)。
//!
//! sake は利用者の終了を知らせないので、順番は覚えて返すだけ (guest/sysq.golden の set・get)。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::word::{FALSE, TRUE};

/// 始めの順番。
const DEFAULT_LEVEL: u32 = 0x280;
/// SHUTDOWN_NORETRY (受け付ける旗はこれだけ)。
const NORETRY: u32 = 1;
/// 知らない旗の最後のエラー。
const BAD_FLAGS: WinError = WinError::code::<0x281>();

/// プロセスの終了の順番。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shutdown {
    /// 順番 (大きいほど先に終わる)。
    pub level: u32,
    /// SHUTDOWN_NORETRY。
    pub flags: u32,
}

impl Default for Shutdown {
    fn default() -> Shutdown {
        Shutdown { level: DEFAULT_LEVEL, flags: 0 }
    }
}

/// 終了の順番の関数の触る所。
pub struct Ordering<'a> {
    /// 呼んだプロセスの順番。
    pub order: &'a mut Shutdown,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// `SetProcessShutdownParameters(順番, 旗)`。
///
/// # 契約
/// - 後: 旗が 0 か SHUTDOWN_NORETRY なら順番と旗を覚えて TRUE で、最後のエラーを変えない。他の旗は何も変えず FALSE と 0x281 @test(the_order_is_read_back) @test(sake::guests sysq::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub const fn set_shutdown_parameters(state: Ordering<'_>, (level, flags): (Number, Flags)) -> Result<Answer, Halt> {
    if flags.0 > NORETRY {
        return Ok(Answer::fail(BAD_FLAGS, FALSE));
    }
    *state.order = Shutdown { level: level.0, flags: flags.0 };
    Ok(Answer::new(TRUE))
}

/// `GetProcessShutdownParameters(順番の出力先, 旗の出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先はアクセス違反
/// - 後: 順番の出力先が NULL なら何も書かず、旗の出力先が NULL なら順番だけを書いて、FALSE と ERROR_NOACCESS。他は両方を書いて TRUE @test(the_order_is_read_back) @test(sake::guests sysq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_shutdown_parameters(mut state: Ordering<'_>, (level, flags): (Va, Va)) -> Result<Answer, Halt> {
    for (out, value) in [(level, state.order.level), (flags, state.order.flags)] {
        if out.get() == 0 {
            return Ok(Answer::fail(WinError::NULL_OUTPUT, FALSE));
        }
        state.guest.write(out, &value.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}
