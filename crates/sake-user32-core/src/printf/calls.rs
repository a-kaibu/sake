//! user32 の wsprintfA・wsprintfW・wvsprintfA の書き出し。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::page::Written;
use sake_winapi::guest::Short;
use super::render::{Stack, broken, render};

/// 処理の関数の見る状態。
pub struct View<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 文字種を変えるときの ANSI のコードページ。
    pub code_page: CodePage,
    /// 引数一つの幅。
    pub width: Word,
}

/// `wvsprintfA(出力, 書式, 引数の列)`。引数は `arguments` から順に並ぶ語。
///
/// # Errors
///
/// [`write`] と同じ。
///
/// # 契約
/// - 後: [`write`] と同じ @test(a_string_is_written) @test(sake::guests wvsprintf::the_default_host_matches_windows)
pub fn wvsprintf_a(view: View<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    write(view, Encoding::Ansi, args)
}

/// 文字種 `encoding` の関数の書式の書き出し: `format` を `arguments` から並ぶ引数で `buffer` へ書く。
///
/// # Errors
///
/// 出力・書式・引数・文字列のどれかが読めないか書けなければ access violation。測っていない書式は扱わない。
///
/// # 契約
/// - 後: 書いた文字と終わりの 0 を出力へ書き、文字の数を返す。最後のエラーは変えない @test(a_string_is_written) @test(a_number_is_written) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows) @test(sake::guests wvsprintf::the_default_host_matches_windows)
pub fn write(view: View<'_>, encoding: Encoding, (buffer, format, arguments): (Va, Va, Va)) -> Result<Answer, Halt> {
    let View { guest, code_page, width } = view;
    let mut stack = Stack { encoding, code_page, guest, slot: arguments, width };
    let format = stack.text(encoding, format)?;
    let Written { units, count } = render(&format, &mut stack)?;
    let count = u32::try_from(count).map_err(|_| broken("書いた文字の数"))?;
    let bytes: Short<u8> = match encoding {
        // A 版の単位はどれも 1 バイトの値 (書式・文字列・`%c` のバイトと ASCII)。
        Encoding::Ansi => units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect(),
        Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    stack.guest.write(buffer, &bytes)?;
    Ok(Answer::new(count))
}
