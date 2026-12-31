//! `CommandLineToArgvW` の処理。分け方と置き方は [`super`]。
//!
//! Windows 実機 (guest/cmdargv.golden) で測った。
//! - 空の行は実行ファイルのパス一つ。成功は最後のエラーを 0 にする。
//! - 答えは LocalFree で放す一つのブロックで、番地の表 (終わりは NULL) の後に字を並べる。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_kernel32_core::codepage::calls::{Length, read_units};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{block, split};
use crate::cases::Shell32Case;
use crate::shell::{Shell, guest, refused};

const fn broken(message: &'static str) -> Halt {
    Halt::Broken(Broken::State(message))
}

/// `CommandLineToArgvW(行, 数の出力先)`。
///
/// # 契約
/// - 拒む: NULL と読めない行、書けない数の出力先、尽きたヒープ
/// - 後: 数の出力先が NULL なら NULL と ERROR_INVALID_PARAMETER。空の行は実行ファイルのパス一つ、他は [`split`] の引数を置いたブロックを返し、数を書いて最後のエラーを 0 にする @test(sake::guests cmdargv::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn command_line_to_argv_w(state: &mut dyn Shell, (line, count): (Va, Va)) -> Result<Answer, Halt> {
    if count.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let unreadable = || refused(Shell32Case::UnreadableCommandLine);
    if line.get() == 0 {
        return Err(unreadable());
    }
    let units = read_units(guest(state), line, Length::Terminated)?.ok_or_else(unreadable)?;
    let arguments = match units.split_last() {
        None | Some((_, [])) => vec![state.exe_path()],
        Some((_, units)) => split(units),
    };
    let word = state.word();
    // 番地の表の大きさは置く所に依らないので、大きさを先に決めてから置く。
    let size = block(0, &arguments, word).and_then(|bytes| u32::try_from(bytes.len()).ok()).ok_or(broken("引数のブロックの大きさ"))?;
    let base = state.heap().take(size, false)?.ok_or_else(|| refused(Shell32Case::HeapExhausted))?;
    let bytes = block(base, &arguments, word).ok_or(broken("引数のブロックの番地"))?;
    let number = u32::try_from(arguments.len()).map_err(|_| broken("引数の数"))?;
    refuse_fault(guest(state).write(Va::new(base), &bytes), Shell32Case::UnwritableOut)?;
    refuse_fault(guest(state).write_words(count, &[number]), Shell32Case::UnwritableOut)?;
    Ok(Answer::fail(WinError::SUCCESS, base))
}
