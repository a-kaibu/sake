//! SendMessageA・SendMessageW。
//!
//! Windows 実機で測った規則:
//! - 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。
//! - 文字を運ぶメッセージを文字種の違うウィンドウへ送るのは、変換を測っていないので扱わない (guest/msgwide.golden)。
//! - 呼んだスレッドの既定の IME のウィンドウは手続きを呼ばずに答える (guest/immwnd.golden)。

use kome::ThreadId;
use sake_core::end::Case;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{Hwnd, Lresult, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{ImeDefault, Letter, SendAsk};
use crate::cases::User32Case;
use crate::stray::{Strays, missing};
use crate::windows::Windows;
use crate::wintext::{Roles, converts};

/// HWND_BROADCAST。
pub(super) const BROADCAST: u32 = 0xFFFF;

/// SendMessage の見る状態。
pub struct Sending<'a> {
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// ウィンドウの文字種。
    pub roles: &'a dyn Roles,
    /// 表に無いハンドルの種類。
    pub strays: Strays<'a>,
    /// 既定の IME のウィンドウ。
    pub ime: &'a dyn ImeDefault,
}

/// SendMessage の引数。
pub type SendArgs = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);

/// 一手の結果。
pub type Turn = Result<Step<SendAsk, ()>, Halt>;

pub(super) fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 文字種 `encoding` の関数 `api` の送り先を決める。
fn route(api: &'static str, state: &Sending<'_>, encoding: Encoding, (hwnd, message, wparam, lparam): SendArgs) -> Turn {
    if hwnd.0 == BROADCAST {
        return Err(refused(User32Case::Broadcast));
    }
    let letter = Letter { message, wparam, lparam };
    if state.ime.default_window(hwnd, state.thread).map_err(refused)? {
        return Ok(Step::Ask(SendAsk::Ime { api, letter }, ()));
    }
    let Some(window) = state.windows.get(&hwnd) else {
        return Ok(Step::Done(missing(&state.strays, hwnd, 0)?));
    };
    if state.roles.encoding(hwnd).is_some_and(|own| own != encoding) && converts(message, wparam) {
        return Err(refused(User32Case::OtherEncodingText));
    }
    Ok(Step::Ask(SendAsk::Window { api, owner: window.thread, hwnd, letter }, ()))
}

/// `SendMessageA`。
///
/// # Errors
///
/// 扱わない送り先。
pub fn send_message_a(state: Sending<'_>, args: SendArgs) -> Turn {
    route("SendMessageA", &state, Encoding::Ansi, args)
}

/// `SendMessageW`。
///
/// # Errors
///
/// 扱わない送り先。
pub fn send_message_w(state: Sending<'_>, args: SendArgs) -> Turn {
    route("SendMessageW", &state, Encoding::Wide, args)
}

macro_rules! sent {
    ($($(#[$doc:meta])* $name:ident = $function:ident;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = SendArgs;
            type State<'a> = Sending<'a>;
            type Ask = SendAsk;
            type Next = ();

            fn start(state: Sending<'_>, args: SendArgs) -> Turn {
                $function(state, args)
            }

            fn resume(_: Sending<'_>, (): (), reply: Lresult) -> Turn {
                Ok(Step::Done(Answer::new(reply.0)))
            }
        }
    )+};
}

sent! {
    /// SendMessageA。
    SendMessageA = send_message_a;
    /// SendMessageW。
    SendMessageW = send_message_w;
}
