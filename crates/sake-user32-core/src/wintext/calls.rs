//! GetWindowTextA・GetWindowTextW・GetWindowTextLengthA・GetWindowTextLengthW・SetWindowTextA・SetWindowTextW・IsWindowUnicode。
//!
//! Windows 実機で測った規則:
//! - GetWindowText は、大きさが 0 でなければ、ウィンドウを確かめる前に入れ物の先頭の一単位を 0 にする (guest/wintext.golden の
//!   silent・gone)。大きさ 0 は送らずに 0 (own.zero)。他は (負でも) WM_GETTEXT (大きさ、入れ物) を送る。
//! - 別のスレッドのウィンドウの GetWindowTextA は、別の入れ物で受ける (guest/othertext.golden)。
//! - 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。文字種の違うウィンドウは扱わない。

use kome::ThreadId;
use sake_core::end::Case;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{DataLength, Hwnd, Lresult};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use super::{Roles, TitleAsk, WM_GETTEXT, WM_GETTEXTLENGTH, WM_SETTEXT};
use crate::cases::User32Case;
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// 題名の関数の見る状態。
pub struct Titles<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// ウィンドウの文字種とタブ。
    pub roles: &'a dyn Roles,
    /// 表に無いハンドルの種類。
    pub strays: Strays<'a>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 一手の結果。答えが決まったか、外へ頼むか。
pub type Turn = Result<Step<TitleAsk, ()>, Halt>;

impl Titles<'_> {
    /// 文字を運ぶメッセージを送る先の持ち主のスレッド。無いウィンドウは、答え `Err` (0 とエラー)。
    fn text_window(&self, encoding: Encoding, hwnd: Hwnd) -> Result<Result<ThreadId, Answer>, Halt> {
        let Some(window) = self.windows.get(&hwnd) else {
            return Ok(Err(missing(&self.strays, hwnd, 0)?));
        };
        match self.roles.encoding(hwnd) {
            Some(own) if own != encoding => Err(refused(User32Case::OtherEncodingText)),
            Some(_) | None => Ok(Ok(window.thread)),
        }
    }
}

/// GetWindowText の A 版か W 版。
fn get_text(api: &'static str, mut state: Titles<'_>, encoding: Encoding, (hwnd, buffer, size): (Hwnd, Va, DataLength)) -> Turn {
    if size.0 != 0 {
        if buffer.get() == 0 {
            return Err(refused(User32Case::NullBuffer));
        }
        state.guest.write(buffer, encoding.terminator())?;
    }
    let owner = match state.text_window(encoding, hwnd)? {
        Ok(owner) => owner,
        Err(answer) => return Ok(Step::Done(answer)),
    };
    if size.0 == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let ask = if owner == state.thread {
        TitleAsk::Send { api, owner, hwnd, message: WM_GETTEXT, wparam: size.0, lparam: buffer.get() }
    } else if encoding == Encoding::Ansi {
        TitleAsk::ReadOther { owner, hwnd, buffer, size: size.0 }
    } else {
        return Err(refused(User32Case::OtherThreadsWindow));
    };
    Ok(Step::Ask(ask, ()))
}

/// GetWindowTextLength と SetWindowText の、送るだけの関数。
fn send(api: &'static str, state: &Titles<'_>, encoding: Encoding, hwnd: Hwnd, (message, lparam): (u32, u32)) -> Turn {
    Ok(match state.text_window(encoding, hwnd)? {
        Ok(owner) => Step::Ask(TitleAsk::Send { api, owner, hwnd, message, wparam: 0, lparam }, ()),
        Err(answer) => Step::Done(answer),
    })
}

/// `GetWindowTextA`。
///
/// # Errors
///
/// 書けない入れ物、扱わないウィンドウ。
pub fn get_window_text_a(state: Titles<'_>, args: (Hwnd, Va, DataLength)) -> Turn {
    get_text("GetWindowTextA", state, Encoding::Ansi, args)
}

/// `GetWindowTextW`。
///
/// # Errors
///
/// 書けない入れ物、扱わないウィンドウ。
pub fn get_window_text_w(state: Titles<'_>, args: (Hwnd, Va, DataLength)) -> Turn {
    get_text("GetWindowTextW", state, Encoding::Wide, args)
}

/// `GetWindowTextLengthA`。
///
/// # Errors
///
/// 扱わないウィンドウ。
pub fn get_window_text_length_a(state: Titles<'_>, (hwnd,): (Hwnd,)) -> Turn {
    send("GetWindowTextLengthA", &state, Encoding::Ansi, hwnd, (WM_GETTEXTLENGTH, 0))
}

/// `GetWindowTextLengthW`。
///
/// # Errors
///
/// 扱わないウィンドウ。
pub fn get_window_text_length_w(state: Titles<'_>, (hwnd,): (Hwnd,)) -> Turn {
    send("GetWindowTextLengthW", &state, Encoding::Wide, hwnd, (WM_GETTEXTLENGTH, 0))
}

/// `SetWindowTextA`。
///
/// # Errors
///
/// 扱わないウィンドウ。
pub fn set_window_text_a(state: Titles<'_>, (hwnd, text): (Hwnd, Va)) -> Turn {
    send("SetWindowTextA", &state, Encoding::Ansi, hwnd, (WM_SETTEXT, text.get()))
}

/// `SetWindowTextW`。
///
/// # Errors
///
/// 扱わないウィンドウ。
pub fn set_window_text_w(state: Titles<'_>, (hwnd, text): (Hwnd, Va)) -> Turn {
    send("SetWindowTextW", &state, Encoding::Wide, hwnd, (WM_SETTEXT, text.get()))
}

/// `IsWindowUnicode`。W で登録したクラスのウィンドウとタブは 1、他は 0。最後のエラーは変えない。
///
/// # Errors
///
/// 無いウィンドウ。
pub fn is_window_unicode(state: Titles<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let encoding = state.roles.encoding(hwnd).ok_or_else(|| refused(User32Case::MissingWindow))?;
    Ok(Answer::new(if state.roles.tab(hwnd) { TRUE } else { encoding.unicode() }))
}

macro_rules! titled {
    ($($(#[$doc:meta])* $name:ident($args:ty) = $function:ident;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Titles<'a>;
            type Ask = TitleAsk;
            type Next = ();

            fn start(state: Titles<'_>, args: $args) -> Turn {
                $function(state, args)
            }

            fn resume(_: Titles<'_>, (): (), reply: Lresult) -> Turn {
                Ok(Step::Done(Answer::new(reply.0)))
            }
        }
    )+};
}

titled! {
    /// GetWindowTextA。
    GetWindowTextA((Hwnd, Va, DataLength)) = get_window_text_a;
    /// GetWindowTextW。
    GetWindowTextW((Hwnd, Va, DataLength)) = get_window_text_w;
    /// GetWindowTextLengthA。
    GetWindowTextLengthA((Hwnd,)) = get_window_text_length_a;
    /// GetWindowTextLengthW。
    GetWindowTextLengthW((Hwnd,)) = get_window_text_length_w;
    /// SetWindowTextA。
    SetWindowTextA((Hwnd, Va)) = set_window_text_a;
    /// SetWindowTextW。
    SetWindowTextW((Hwnd, Va)) = set_window_text_w;
}
