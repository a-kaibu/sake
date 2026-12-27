//! 列の値だけを尋ねる関数の処理 (GetMessageTime・GetMessagePos・GetMessageExtraInfo・InSendMessage)。
//!
//! Windows 実機 (guest/msgstate.golden・childproc.golden) で測った規則: 時刻・位置・追加の語は取り出すたびに替わり、まだ取り出して
//! いなければ 0。どれも最後のエラーを変えない。

#[cfg(test)]
mod tests;

use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::Last;

/// `GetMessageTime()`。
///
/// # 契約
/// - 後: 最後に取り出したメッセージの時刻 @test(the_last_values_are_answered) @test(sake::guests msgstate::the_default_host_matches_windows)
pub const fn get_message_time(last: Last, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(last.time))
}

/// `GetMessagePos()`。
///
/// # 契約
/// - 後: 最後に取り出したメッセージの位置 (下位の語が横、上位の語が縦) @test(the_last_values_are_answered) @test(sake::guests msgstate::the_default_host_matches_windows)
pub const fn get_message_pos(last: Last, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(last.pos))
}

/// `GetMessageExtraInfo()`。
///
/// # 契約
/// - 後: 最後に取り出したメッセージの追加の語か、その後で SetMessageExtraInfo が置いた値 @test(the_last_values_are_answered) @test(sake::guests inputextra::the_default_host_matches_windows)
pub const fn get_message_extra_info(last: Last, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(last.extra))
}

/// `InSendMessage()`。`replying` は、呼んだスレッドが別のスレッドから送られたメッセージを手続きで処理している最中か。
///
/// # 契約
/// - 後: 処理している間は TRUE、他は FALSE @test(the_last_values_are_answered) @test(sake::guests childproc::the_default_host_matches_windows)
pub const fn in_send_message(replying: bool, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(if replying { TRUE } else { FALSE }))
}
