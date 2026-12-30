//! 列の値だけを尋ねる関数の処理 (GetMessageTime・GetMessagePos・GetMessageExtraInfo・InSendMessage・InSendMessageEx)。
//!
//! Windows 実機 (guest/msgstate.golden・childproc.golden) で測った規則: 時刻・位置・追加の語は取り出すたびに替わり、まだ取り出して
//! いなければ 0。どれも最後のエラーを変えない。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::Reserved;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Last, SenderKind};
use crate::cases::User32Case;

/// ISMEX_SEND (SendMessageA で送られた)。
const ISMEX_SEND: u32 = 1;
/// ISMEX_REPLIED (ReplyMessage で先に答えた)。
const ISMEX_REPLIED: u32 = 8;
/// ISMEX_NOTIFY (SendNotifyMessageA で送られた)。
const ISMEX_NOTIFY: u32 = 2;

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

/// InSendMessageEx の答え: 一番内側の送り手 `innermost` の種類と、ReplyMessage で先に答えたか。
///
/// # 契約
/// - 後: 送り手が無ければ ISMEX_NOSEND (0)、SendNotifyMessageA なら ISMEX_NOTIFY (2)、SendMessageA なら ISMEX_SEND (1) で、先に答えていれば ISMEX_REPLIED (8) も (guest/notify.golden の in_send_ex、guest/queuestat.golden の sent.handled)。先に答えた送り手が終わっていれば、ISMEX_SEND でなく ISMEX_NOTIFY になる (guest/queuestat.golden の gone.handled) @kani(user_in_send_ex) @test(the_extended_answer_follows_the_sender) @test(sake::guests notify::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
pub(super) const fn in_send_ex(innermost: Option<(SenderKind, bool)>) -> u32 {
    match innermost {
        None => 0,
        Some((SenderKind::Notify, _)) => ISMEX_NOTIFY,
        Some((SenderKind::Waiting | SenderKind::Exited, false)) => ISMEX_SEND,
        Some((SenderKind::Waiting, true)) => ISMEX_SEND | ISMEX_REPLIED,
        Some((SenderKind::Exited, true)) => ISMEX_NOTIFY | ISMEX_REPLIED,
    }
}

/// `InSendMessageEx(reserved)`。`innermost` は一番内側の送り手の種類と先に答えたか。
///
/// # Errors
///
/// NULL でない予約は扱わない。
///
/// # 契約
/// - 後: [`in_send_ex`] の答え。最後のエラーは変えない (guest/notify.golden) @test(the_extended_answer_follows_the_sender) @test(sake::guests notify::the_default_host_matches_windows)
pub fn in_send_message_ex(innermost: Option<(SenderKind, bool)>, (reserved,): (Reserved,)) -> Result<Answer, Halt> {
    if reserved.0 != 0 {
        return Err(Halt::Refused(Case::from(User32Case::InSendMessageExReserved)));
    }
    Ok(Answer::new(in_send_ex(innermost)))
}
