//! 利用者の名前 (advapi32 の `GetUserNameA`・`W`)。利用者は shell32 の特別なフォルダー (`C:\Users\sake\...`) と同じ `sake`。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{USER_NAME, user_name_wide};

/// 利用者の名前の長さ (終わりの 0 を含む)。
const NAME_SIZE: u32 = 5;
const _: () = assert!(USER_NAME.len() == 4, "名前の長さは NAME_SIZE より 1 小さい");

/// A 版で収まらないときに大きさへ書く値: 要る長さの倍 (Windows 実機 guest/username.golden の short・one・zero の twice)。
const SHORT_SIZE: u32 = 10;

/// `GetUserNameA(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 収まれば名前と 0 を書いて長さを書き TRUE (最後のエラーは変えない)。収まらなければ入れ物に触れず要る長さの倍を書き、ERROR_INSUFFICIENT_BUFFER で
///   FALSE @test(a_name_is_written_as_far_as_it_fits) @test(sake::guests username::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_user_name_a(mut guest: Guest<'_>, (buffer, size): (Va, Va)) -> Result<Answer, Halt> {
    let [room] = guest.words(size)?;
    if room < NAME_SIZE {
        guest.write_words(size, &[SHORT_SIZE])?;
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    guest.write(buffer, &Encoding::Ansi.spelled(USER_NAME))?;
    guest.write_words(size, &[NAME_SIZE])?;
    Ok(Answer::new(1))
}

/// `GetUserNameW(入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 入る分の初めの文字を書いて、いつも終わりの 0 を含めた長さを書く。収まれば TRUE (最後のエラーは変えない)、収まらなければ
///   ERROR_INSUFFICIENT_BUFFER で FALSE @test(a_name_is_written_as_far_as_it_fits) @test(sake::guests username::the_default_host_matches_windows) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_user_name_w(mut guest: Guest<'_>, (buffer, size): (Va, Va)) -> Result<Answer, Halt> {
    let [room] = guest.words(size)?;
    let written = user_name_wide(room);
    if !written.is_empty() {
        guest.write(buffer, &written)?;
    }
    guest.write_words(size, &[NAME_SIZE])?;
    Ok(if room < NAME_SIZE { Answer::fail(WinError::INSUFFICIENT_BUFFER, 0) } else { Answer::new(1) })
}
