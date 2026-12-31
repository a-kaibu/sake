//! IsDialogMessageA・W: 取り出したメッセージがダイアログ (か子) へのものなら配って TRUE。
//!
//! Windows 実機 (guest/bootdlg.golden): ダイアログのクラスでない、ダイアログの欄を持つウィンドウでも同じ。
//! キーと左のボタンは [`crate::dialog::navigate`] が扱う。hwnd が NULL のメッセージ (WM_QUIT) は、ダイアログを壊した後でも 0 で、
//! 最後のエラーを変えない。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_kernel32_core::encoding::Encoding;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::portable::MsgAt;
use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::dialog::end::{Act, Sequence};
use crate::dialog::keyboard::{Input, Keyboard, dispatch, refused};
use crate::dialog::navigate::{clicked, pressed, typed};
use crate::dialog::walk::{Route, route};
use crate::message::Msg;
use crate::wintext::converts;
use sake_winapi::args::MessageNumber;
use sake_winapi::portable::MessageWparam;

/// WM_TIMER。
const WM_TIMER: u32 = 0x0113;

/// IsDialogMessage の借りる状態。
pub struct Pressing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ダイアログと画面の状態。
    pub keyboard: &'a mut dyn Keyboard,
}

/// 続き (戻り値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pressed(u32);

/// 一手の結果。
pub type Turn = Result<Step<Sequence, Pressed>, Halt>;

const fn done(value: u32) -> Turn {
    Ok(Step::Done(Answer::new(value)))
}

const fn then(acts: Vec<Act>) -> Turn {
    Ok(Step::Ask(Sequence { acts, value: TRUE }, Pressed(TRUE)))
}

/// MSG を読む。
fn read(guest: &mut Guest<'_>, at: MsgAt) -> Result<Msg, Halt> {
    let bytes = guest.read_vec(at.at(), Msg::len(at.width()))?;
    Msg::from_bytes(at.width(), &bytes).ok_or(Halt::Broken(Broken::State("MSG の長さが違う")))
}

/// 文字種 `encoding` の関数でメッセージを扱う。
fn handle(state: Pressing<'_>, encoding: Encoding, (hwnd, msg): (Hwnd, MsgAt)) -> Turn {
    let Pressing { mut guest, thread, keyboard } = state;
    let message = read(&mut guest, msg)?;
    // 無いダイアログは 0 で、最後のエラーを変えない (guest/dlgmsgw.golden)。
    if message.hwnd == 0 || !keyboard.windows().contains_key(&hwnd) {
        return done(FALSE);
    }
    let target = Hwnd(message.hwnd);
    if target != hwnd && !keyboard.windows().descendants(hwnd).contains(&target) {
        return done(FALSE);
    }
    if message.message == WM_TIMER && message.lparam != 0 {
        return Err(refused(User32Case::DialogTimerProc));
    }
    if keyboard.windows().get(&target).is_none_or(|window| window.thread != thread) {
        return Err(refused(User32Case::MessageToOtherThreadWindow));
    }
    let input = Input { dialog: hwnd, message, msg: Some(msg.at().get()) };
    match route(message.message) {
        Route::Unmeasured => return Err(refused(User32Case::DialogInputMessage)),
        Route::Key => return then(pressed(keyboard, input)?),
        Route::Char => return then(typed(keyboard, input)?),
        Route::Click if target != hwnd => return then(clicked(keyboard, thread, hwnd, message)?),
        Route::Click | Route::Dispatch => {}
    }
    // キャレットの点滅は DispatchMessageA と同じく手続きへ送らない。
    if keyboard.blinks(&message) {
        return then(vec![Act::Blink(target)]);
    }
    if keyboard.encoding(target).is_some_and(|own| own != encoding) && converts(MessageNumber(message.message), MessageWparam(message.wparam)) {
        return Err(refused(User32Case::OtherEncodingText));
    }
    then(vec![dispatch(message)?])
}

macro_rules! pressing {
    ($($(#[$doc:meta])* $name:ident = $encoding:ident;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (Hwnd, MsgAt);
            type State<'a> = Pressing<'a>;
            type Ask = Sequence;
            type Next = Pressed;

            fn start(state: Pressing<'_>, args: (Hwnd, MsgAt)) -> Turn {
                handle(state, Encoding::$encoding, args)
            }

            fn resume(_: Pressing<'_>, Pressed(value): Pressed, (): ()) -> Turn {
                done(value)
            }
        }
    )+};
}

pressing! {
    /// `IsDialogMessageA(hwnd, msg)`。
    ///
    /// # 契約
    /// - 拒む: 測っていない入力のメッセージ、[`crate::dialog::navigate`] の拒むもの、手続きのある WM_TIMER、別のスレッドのウィンドウ
    /// - 後: メッセージの宛先が `hwnd` かその子孫なら、押したキーと左のボタンは [`crate::dialog::navigate`] の扱いをし、他は手続きへ配って TRUE。
    ///   宛先が他なら何もせず 0 @test(a_message_for_another_window_is_left) @test(sake::guests bootdlg::the_default_host_matches_windows)
    IsDialogMessageA = Ansi;
    /// `IsDialogMessageW(hwnd, msg)`。
    ///
    /// # 契約
    /// - 後: [`IsDialogMessageA`] の Wide の呼び出し @test(sake::guests dlgmsgw::the_default_host_matches_windows)
    IsDialogMessageW = Wide;
}
