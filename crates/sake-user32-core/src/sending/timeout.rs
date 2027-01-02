//! `SendMessageTimeoutA`・`SendMessageTimeoutW`。同じスレッドのウィンドウは待たないので、旗と期限は結果を変えない。
//!
//! Windows 実機 guest/sendtimeout.golden。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_winapi::args::{Flags, Hwnd, Lresult, MessageNumber, Millis};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::TRUE;

use super::Letter;
use super::calls::{BROADCAST, Sending, refused};
use crate::cases::User32Case;
use crate::notify::timeout_flags_known;
use crate::wintext::converts;

/// SendMessageTimeout の引数。
pub type TimeoutArgs = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam, Flags, Millis, Va);

/// SendMessageTimeout の見る状態。
pub struct Timing<'a> {
    /// 送り先を決める状態。
    pub sending: Sending<'a>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 呼んだスレッドの手続きを呼ぶ頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// 送り先。
    pub hwnd: Hwnd,
    /// 送る関数の名前。
    pub api: &'static str,
    /// 送るもの。
    pub letter: Letter,
}

impl Ask for Call {
    type Reply = Lresult;
}

/// `out` が NULL でなければ `value` を書く。
fn write(guest: &mut Guest<'_>, out: Va, value: u32) -> Result<(), Halt> {
    if out.get() == 0 {
        return Ok(());
    }
    refuse_fault(guest.write_words(out, &[value]), User32Case::UnwritableSendResult)
}

/// `SendMessageTimeoutA` (`L` が [`Ansi`](sake_winapi::args::Ansi)) と `SendMessageTimeoutW`。
///
/// # 契約
/// - 拒む: `HWND_BROADCAST`、知らない旗、別のスレッドのウィンドウ、既定の IME のウィンドウ、中身の変わるメッセージを文字種の違うウィンドウへ送るもの、書けない `out` は止まる
/// - 後: 無いウィンドウは `out` に 0 を書き `ERROR_INVALID_WINDOW_HANDLE` で 0。他は手続きを呼び、答えを `out` に書いて TRUE。手続きの置いた最後のエラーは変えない @test(a_timeout_writes_the_result) @test(sake::guests sendtimeout::the_default_host_matches_windows)
pub struct SendMessageTimeout<L>(PhantomData<L>);

impl<L: Letters> Operation for SendMessageTimeout<L> {
    type Args = TimeoutArgs;
    type State<'a> = Timing<'a>;
    type Ask = Call;
    type Next = Va;

    fn start(mut view: Timing<'_>, (hwnd, message, wparam, lparam, flags, _, out): TimeoutArgs) -> Result<Step<Call, Va>, Halt> {
        let (api, encoding) = (L::ENCODING.pick("SendMessageTimeoutA", "SendMessageTimeoutW"), L::ENCODING);
        let state = &view.sending;
        if hwnd.0 == BROADCAST {
            return Err(refused(User32Case::Broadcast));
        }
        if !timeout_flags_known(flags.0) {
            return Err(refused(User32Case::OtherSendTimeoutFlags));
        }
        if state.ime.default_window(hwnd, state.thread).map_err(refused)? {
            return Err(refused(User32Case::SendTimeoutToImeWindow));
        }
        let Some(owner) = state.windows.get(&hwnd).map(|window| window.thread) else {
            write(&mut view.guest, out, 0)?;
            return Ok(Step::Done(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0)));
        };
        if state.roles.encoding(hwnd).is_some_and(|own| own != encoding) && converts(message, wparam) {
            return Err(refused(User32Case::OtherEncodingText));
        }
        if owner != state.thread {
            return Err(refused(User32Case::OtherThreadsWindow));
        }
        Ok(Step::Ask(Call { api, hwnd, letter: Letter { message, wparam, lparam } }, out))
    }

    fn resume(mut view: Timing<'_>, out: Va, reply: Lresult) -> Result<Step<Call, Va>, Halt> {
        write(&mut view.guest, out, reply.0)?;
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
