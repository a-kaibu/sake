//! 再起動の登録 (`RegisterApplicationRestart`・`UnregisterApplicationRestart`・`GetApplicationRestartSettings`)。
//!
//! sake は落ちたプロセスを起こし直さないので、登録は覚えて答えるだけ (guest/miscq.golden の register と settings)。

mod cases;
#[cfg(test)]
mod tests;

use sake_save::Save;
pub use cases::RestartCase;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::thread::access::CURRENT_PROCESS;

/// HRESULT の S_OK。
const DONE: u32 = 0;
/// 登録の無いプロセスへの問い (HRESULT_FROM_WIN32(ERROR_NOT_FOUND))。
const NOT_REGISTERED: u32 = 0x8007_0490;
/// 入れ物が足りない (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
const SHORT: u32 = 0x8007_007A;
/// 登録できる一番長いコマンド行の単位の数 (RESTART_MAX_CMD_LINE から終わりの 0 を除く)。
const LONGEST: usize = 1023;

/// 再起動の登録。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Registration {
    /// コマンド行の単位。
    command: Vec<u16>,
    /// 旗。
    flags: u32,
}

/// 再起動の登録の関数の触る所。
pub struct Restarting<'a> {
    /// 呼んだプロセスの登録。
    pub registered: &'a mut Option<Registration>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: RestartCase) -> Halt {
    Halt::Refused(case.into())
}

/// `RegisterApplicationRestart(コマンド行, 旗)`。
///
/// # 契約
/// - 拒む: 長すぎるコマンド行は扱わない使い方。読めないコマンド行はアクセス違反
/// - 後: コマンド行 (NULL は空) と旗を覚えて S_OK。登録の無いところへの登録は最後のエラーを 0 にする @test(a_registration_is_read_back) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn register_restart(mut state: Restarting<'_>, (command, flags): (Va, Flags)) -> Result<Answer, Halt> {
    let command = if command.get() == 0 { Vec::new() } else { state.guest.wide_string(command, LONGEST.saturating_add(1))?.filter(|units| units.len() <= LONGEST).ok_or_else(|| refused(RestartCase::CommandTooLong))? };
    let first = state.registered.is_none();
    *state.registered = Some(Registration { command, flags: flags.0 });
    Ok(if first { Answer::fail(WinError::SUCCESS, DONE) } else { Answer::new(DONE) })
}

/// `UnregisterApplicationRestart()`。
///
/// # 契約
/// - 後: 登録を忘れて S_OK (登録が無くても) @test(a_registration_is_read_back) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 無い。
pub fn unregister_restart(state: Restarting<'_>, (): ()) -> Result<Answer, Halt> {
    *state.registered = None;
    Ok(Answer::new(DONE))
}

/// `GetApplicationRestartSettings(プロセス, 入れ物, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 自分の疑似ハンドルでないプロセスは扱わない使い方。読み書きできない番地はアクセス違反
/// - 後: 登録が無ければ E_NOT_FOUND で何も書かない。他は 0 を含めた大きさと旗を書き、NULL の入れ物なら S_OK、足りれば内容と 0 を書いて S_OK、足りなければ 0 を一つ書いて ERROR_INSUFFICIENT_BUFFER の HRESULT @test(a_registration_is_read_back) @test(sake::guests miscq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn restart_settings(mut state: Restarting<'_>, (process, buffer, size, flags): (Handle, Va, Va, Va)) -> Result<Answer, Halt> {
    if process != CURRENT_PROCESS {
        return Err(refused(RestartCase::OtherProcess));
    }
    let Some(registration) = state.registered.as_ref() else { return Ok(Answer::new(NOT_REGISTERED)) };
    let [given] = state.guest.words::<1>(size)?;
    let units: Vec<u16> = registration.command.iter().copied().chain([0]).collect();
    let needed = u32::try_from(units.len()).map_err(|_| refused(RestartCase::CommandTooLong))?;
    state.guest.write(size, &needed.to_le_bytes())?;
    state.guest.write(flags, &registration.flags.to_le_bytes())?;
    if buffer.get() == 0 {
        return Ok(Answer::new(DONE));
    }
    if given < needed {
        if given != 0 {
            state.guest.write(buffer, &[0, 0])?;
        }
        return Ok(Answer::new(SHORT));
    }
    state.guest.write(buffer, &units.iter().flat_map(|unit| unit.to_le_bytes()).collect::<Vec<u8>>())?;
    Ok(Answer::new(DONE))
}
