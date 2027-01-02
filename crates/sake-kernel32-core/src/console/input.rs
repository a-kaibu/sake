//! コンソールの入力の記録と画面を埋める関数 (`ReadConsoleInput`・`PeekConsoleInput`・`WriteConsoleInput`・
//! `FillConsoleOutputCharacter`・`FillConsoleOutputAttribute`)。
//!
//! sake のプロセスの標準の入出力はコンソールでないので、どれも失敗するが、数の受け取り先には Windows も書く
//! (guest/concalls.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::args::{DataLength, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::console::calls::{Asked, Consoled, refuse};
use crate::handles::{Handle, Handles};

/// 入力の記録と画面の関数の触る所。
pub struct Records<'a> {
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 数の受け取り先 `count` に `value` を書いてから、ハンドル `handle` へ `asked` を求めた答えを返す。
///
/// # 契約
/// - 拒む: 書けない受け取り先はアクセス違反。[`refuse`] の拒むハンドル
/// - 後: 上の通り @test(counts_are_written_before_refusing) @test(sake::guests concalls::the_default_host_matches_windows)
fn counted(mut state: Records<'_>, handle: Handle, asked: Asked, (count, value): (Va, Option<u32>)) -> Result<Answer, Halt> {
    if let Some(value) = value {
        state.guest.write(count, &value.to_le_bytes())?;
    }
    refuse(&Consoled { handles: state.handles }, handle, asked)
}

/// `ReadConsoleInput(ハンドル, 記録, 数, 読んだ数)`。
///
/// # 契約
/// - 後: 読んだ数に 0 を書き、入力から読むハンドルの断り方で断る @test(counts_are_written_before_refusing) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// [`counted`] の拒むもの。
pub fn read_console_input(state: Records<'_>, (handle, _, _, count): (Handle, Va, DataLength, Va)) -> Result<Answer, Halt> {
    counted(state, handle, Asked::Read, (count, Some(0)))
}

/// `PeekConsoleInput(ハンドル, 記録, 数, 読んだ数)`。
///
/// # 契約
/// - 後: 読んだ数に 0 を書き、画面と入力のハンドルの断り方で断る @test(counts_are_written_before_refusing) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// [`counted`] の拒むもの。
pub fn peek_console_input(state: Records<'_>, (handle, _, _, count): (Handle, Va, DataLength, Va)) -> Result<Answer, Halt> {
    counted(state, handle, Asked::Screen, (count, Some(0)))
}

/// `WriteConsoleInput(ハンドル, 記録, 数, 書いた数)`。
///
/// # 契約
/// - 後: ハンドルが NULL なら書いた数に 0 を書き (他は Windows も値を決めないので触れない)、断る @test(counts_are_written_before_refusing) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// [`counted`] の拒むもの。
pub fn write_console_input(state: Records<'_>, (handle, _, _, count): (Handle, Va, DataLength, Va)) -> Result<Answer, Halt> {
    counted(state, handle, Asked::Screen, (count, (handle.0 == 0).then_some(0)))
}

/// `FillConsoleOutputCharacter(ハンドル, 文字, 長さ, 位置, 書いた数)` と `FillConsoleOutputAttribute`。
///
/// # 契約
/// - 後: 書いた数にハンドルが NULL なら 0、他は長さを書き、断る @test(counts_are_written_before_refusing) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// [`counted`] の拒むもの。
pub fn fill_console_output(state: Records<'_>, (handle, _, length, _, count): (Handle, Number, DataLength, Number, Va)) -> Result<Answer, Halt> {
    let value = if handle.0 == 0 { 0 } else { length.0 };
    counted(state, handle, Asked::Screen, (count, Some(value)))
}
