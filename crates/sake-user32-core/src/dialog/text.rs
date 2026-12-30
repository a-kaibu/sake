//! ダイアログの項目の文字列: SetDlgItemTextA・W と GetDlgItemTextA・W。子の番号を引き、あとは [`crate::wintext::calls`]。

#[cfg(test)]
mod tests;

use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{DataLength, Hwnd, Lresult, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::dialog::calls::child_by_id;
use crate::stray::{Strays, missing};
use crate::windows::Windows;
use crate::wintext::TitleAsk;
use crate::wintext::calls::{Titles, Turn, get_window_text_a, get_window_text_w, set_window_text_a, set_window_text_w};

/// 最後のエラーを 0 にしてから行う題名の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleared(pub TitleAsk);

impl Ask for Cleared {
    type Reply = Lresult;
}

/// 親 `hwnd` の番号 `id` の子。無い親や子は、`value` を返して最後のエラーを書く答え。
pub(crate) fn item(windows: &Windows, strays: &Strays<'_>, hwnd: Hwnd, id: Number, value: u32) -> Result<Result<Hwnd, Answer>, Halt> {
    if !windows.contains_key(&hwnd) {
        return Ok(Err(missing(strays, hwnd, value)?));
    }
    Ok(match child_by_id(windows, hwnd, id.0) {
        Some(child) => Ok(child),
        None => Err(Answer::fail(WinError::CONTROL_ID_NOT_FOUND, value)),
    })
}

/// `SetDlgItemTextA(dialog, id, text)`。子があれば最後のエラーを 0 にする (Windows 実機 guest/dialog.golden の settext.error)。
pub struct SetDlgItemTextA;

impl Operation for SetDlgItemTextA {
    type Args = (Hwnd, Number, Va);
    type State<'a> = Titles<'a>;
    type Ask = Cleared;
    type Next = ();

    /// # 契約
    /// - 拒む: SetWindowTextA の拒むもの
    /// - 後: 子があれば最後のエラーを 0 にして WM_SETTEXT を送り、その答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で FALSE
    ///   @test(the_child_with_the_number_is_the_one_asked) @test(sake::guests dialog::the_default_host_matches_windows)
    fn start(state: Titles<'_>, (hwnd, id, text): (Hwnd, Number, Va)) -> Result<Step<Cleared, ()>, Halt> {
        let child = match item(state.windows, &state.strays, hwnd, id, 0)? {
            Ok(child) => child,
            Err(answer) => return Ok(Step::Done(answer)),
        };
        Ok(match set_window_text_a(state, (child, text))? {
            Step::Ask(ask, ()) => Step::Ask(Cleared(ask), ()),
            Step::Done(answer) => Step::Done(answer),
        })
    }

    fn resume(_: Titles<'_>, (): (), reply: Lresult) -> Result<Step<Cleared, ()>, Halt> {
        Ok(Step::Done(Answer::new(reply.0)))
    }
}

/// GetDlgItemText の A 版か W 版。無い子は入れ物の先頭の一単位を 0 にする。
fn get_text(mut state: Titles<'_>, encoding: Encoding, (hwnd, id, buffer, size): (Hwnd, Number, Va, DataLength)) -> Turn {
    match item(state.windows, &state.strays, hwnd, id, 0)? {
        Ok(child) => match encoding {
            Encoding::Ansi => get_window_text_a(state, (child, buffer, size)),
            Encoding::Wide => get_window_text_w(state, (child, buffer, size)),
        },
        Err(answer) => {
            if size.0 != 0 {
                state.guest.write(buffer, encoding.terminator())?;
            }
            Ok(Step::Done(answer))
        }
    }
}

/// `SetDlgItemTextW(dialog, id, text)`。最後のエラーは変えない (Windows 実機 guest/dlgtextw.golden の set.japanese)。
pub struct SetDlgItemTextW;

impl Operation for SetDlgItemTextW {
    type Args = (Hwnd, Number, Va);
    type State<'a> = Titles<'a>;
    type Ask = TitleAsk;
    type Next = ();

    /// # 契約
    /// - 拒む: SetWindowTextW の拒むもの
    /// - 後: 子があれば WM_SETTEXT を送り、その答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で FALSE
    ///   @test(the_child_with_the_number_is_the_one_asked) @test(sake::guests dlgtextw::the_default_host_matches_windows)
    fn start(state: Titles<'_>, (hwnd, id, text): (Hwnd, Number, Va)) -> Turn {
        match item(state.windows, &state.strays, hwnd, id, 0)? {
            Ok(child) => set_window_text_w(state, (child, text)),
            Err(answer) => Ok(Step::Done(answer)),
        }
    }

    fn resume(_: Titles<'_>, (): (), reply: Lresult) -> Turn {
        Ok(Step::Done(Answer::new(reply.0)))
    }
}

macro_rules! item_text {
    ($($(#[$doc:meta])* $name:ident = $encoding:expr;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (Hwnd, Number, Va, DataLength);
            type State<'a> = Titles<'a>;
            type Ask = TitleAsk;
            type Next = ();

            fn start(state: Titles<'_>, args: (Hwnd, Number, Va, DataLength)) -> Turn {
                get_text(state, $encoding, args)
            }

            fn resume(_: Titles<'_>, (): (), reply: Lresult) -> Turn {
                Ok(Step::Done(Answer::new(reply.0)))
            }
        }
    )+};
}

item_text! {
    /// `GetDlgItemTextA(dialog, id, buffer, size)`: 子の GetWindowTextA の答え。
    GetDlgItemTextA = Encoding::Ansi;
    /// `GetDlgItemTextW(dialog, id, buffer, size)`: 子の GetWindowTextW の答え。
    GetDlgItemTextW = Encoding::Wide;
}
