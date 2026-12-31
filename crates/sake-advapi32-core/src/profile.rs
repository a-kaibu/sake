//! 利用者のフォルダー (userenv の `GetUserProfileDirectoryW`)。rg.exe は `USERPROFILE` が無いときに利用者のフォルダーをこれで調べる。
//!
//! 利用者は shell32 の特別なフォルダー (`C:\Users\sake\...`) と同じ `sake`。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::Object;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::token::calls::{EFFECTIVE_TOKEN, PROCESS_TOKEN, THREAD_TOKEN, Tokens, failed};

/// 利用者のフォルダー。
const PROFILE: &str = r"C:\Users\sake";
/// [`PROFILE`] の文字数 (終わりの 0 を含む)。
const NEEDED: u32 = 14;
const _: () = assert!(PROFILE.len() + 1 == 14, "長さは NEEDED");

/// 長さ `room` 文字の入れ物に書くバイト。足りなければ、入るだけの文字と終わりの 0 (guest/userenv.golden の short)。
fn copied(room: u32) -> Vec<u8> {
    let Some(kept) = room.min(NEEDED).checked_sub(1) else { return Vec::new() };
    PROFILE.encode_utf16().take(sake_num::host_len(kept)).chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// `token` が中身を読めるトークンか: プロセスと使うトークンの疑似ハンドル、なりすまし中のスレッドのトークンの疑似ハンドル、
/// TOKEN_QUERY のあるトークンのハンドル。他のハンドル (権利の足りないトークン、トークンでない物、閉じた物) は読めない。
fn readable(tokens: &mut Tokens<'_>, token: Handle) -> bool {
    match token {
        PROCESS_TOKEN | EFFECTIVE_TOKEN => true,
        THREAD_TOKEN => tokens.threads.worn(tokens.thread).is_some(),
        _ => matches!(tokens.threads.handles().get(token), Some(Object::Token(rights, _)) if rights.query()),
    }
}

/// `GetUserProfileDirectoryW(トークン, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: 長さや入れ物を読み書きできなければ `Fault`
/// - 後: NULL のトークンは ERROR_INVALID_HANDLE、長さが NULL なら ERROR_INVALID_PARAMETER、読めないトークンは ERROR_INVALID_HANDLE で、
///   どれも何も書かない。入れ物が NULL でなければ名前を入るだけ書き、長さへ要る長さを書く。全て入れば最後のエラーを 0 にして TRUE、
///   入らなければ ERROR_INSUFFICIENT_BUFFER で FALSE @test(a_folder_is_written_as_far_as_it_fits) @test(only_readable_tokens_have_a_folder)
///   @test(sake::guests usertoken::the_default_host_matches_windows) @test(sake::guests userenv::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_user_profile_directory_w(mut tokens: Tokens<'_>, (token, buffer, size): (Handle, Va, Va)) -> Result<Answer, Halt> {
    if token == Handle(0) {
        return Ok(failed(WinError::INVALID_HANDLE));
    }
    if size.get() == 0 {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    if !readable(&mut tokens, token) {
        return Ok(failed(WinError::INVALID_HANDLE));
    }
    let [room] = tokens.guest.words(size)?;
    if buffer.get() != 0 && room != 0 {
        tokens.guest.write(buffer, &copied(room))?;
    }
    tokens.guest.write_words(size, &[NEEDED])?;
    Ok(if buffer.get() != 0 && room >= NEEDED { Answer::fail(WinError::SUCCESS, 1) } else { failed(WinError::INSUFFICIENT_BUFFER) })
}
