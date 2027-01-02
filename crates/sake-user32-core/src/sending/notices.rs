//! `SendNotifyMessageA`・`SendNotifyMessageW`。手続きを呼ぶことと、別のスレッドへ渡すことは DLL に尋ねる。
//!
//! Windows 実機 guest/notify.golden・wideclass.golden。

use std::marker::PhantomData;
use kome::ThreadId;
use sake_winapi::encoding::Letters;
use sake_winapi::args::{Hwnd, Lresult};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::FALSE;

use super::Letter;
use super::calls::{BROADCAST, SendArgs, Sending, refused};
use crate::cases::User32Case;
use crate::notify::{Notify, Refusal, notify};
use crate::wintext::converts;

/// 知らせを届ける頼み。手続きの答えは使わずに TRUE で戻る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deliver {
    /// 送る関数の名前。
    pub api: &'static str,
    /// ウィンドウを作ったスレッド。
    pub owner: ThreadId,
    /// 送り先。
    pub hwnd: Hwnd,
    /// 送るもの。
    pub letter: Letter,
}

impl Ask for Deliver {
    type Reply = Lresult;
}

/// 知らせを断る最後のエラー。
const fn error(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::SyncOnly => WinError::MESSAGE_SYNC_ONLY,
        Refusal::InvalidParameter => WinError::INVALID_PARAMETER,
        Refusal::InvalidAddress => WinError::INVALID_ADDRESS,
        Refusal::AccessDenied => WinError::ACCESS_DENIED,
        Refusal::InvalidWindowHandle => WinError::INVALID_WINDOW_HANDLE,
    }
}

/// `SendNotifyMessageA` (`L` が [`Ansi`](sake_winapi::args::Ansi)) と `SendNotifyMessageW`。
///
/// # 契約
/// - 拒む: `HWND_BROADCAST`、無いウィンドウ (測っていない)、ポインタを渡すメッセージの測っていない lParam、中身の変わるメッセージを文字種の違うウィンドウへ送るものは止まる
/// - 後: ポインタを渡すメッセージは [`notify`] の答えで FALSE。他は届ける頼みを出し、TRUE で戻る。最後のエラーを変えない @test(a_notify_follows_its_number) @test(sake::guests notify::the_default_host_matches_windows) @test(sake::guests wideclass::the_default_host_matches_windows)
pub struct SendNotifyMessage<L>(PhantomData<L>);

impl<L: Letters> Operation for SendNotifyMessage<L> {
    type Args = SendArgs;
    type State<'a> = Sending<'a>;
    type Ask = Deliver;
    type Next = ();

    fn start(state: Sending<'_>, (hwnd, message, wparam, lparam): SendArgs) -> Result<Step<Deliver, ()>, Halt> {
        let (api, encoding) = (L::ENCODING.pick("SendNotifyMessageA", "SendNotifyMessageW"), L::ENCODING);
        if hwnd.0 == BROADCAST {
            return Err(refused(User32Case::Broadcast));
        }
        // 無いウィンドウへの知らせは測っていない。
        let owner = state.windows.get(&hwnd).map(|window| window.thread).ok_or(refused(User32Case::MissingWindow))?;
        match notify(message.0, lparam.value == 0) {
            Notify::Sends => {}
            Notify::Fails(refusal) => return Ok(Step::Done(Answer::fail(error(refusal), FALSE))),
            Notify::FailsSilently => return Ok(Step::Done(Answer::new(FALSE))),
            Notify::Unmeasured => return Err(refused(User32Case::PostedPointer)),
        }
        if state.roles.encoding(hwnd).is_some_and(|own| own != encoding) && converts(message, wparam) {
            return Err(refused(User32Case::OtherEncodingText));
        }
        Ok(Step::Ask(Deliver { api, owner, hwnd, letter: Letter { message, wparam, lparam } }, ()))
    }

    fn resume(_: Sending<'_>, (): (), reply: Lresult) -> Result<Step<Deliver, ()>, Halt> {
        Ok(Step::Done(Answer::new(reply.0)))
    }
}
