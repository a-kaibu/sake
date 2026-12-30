//! ダイアログの項目へのメッセージ送り: SendDlgItemMessageA・W。子の番号を引き、あとは [`crate::sending::calls`]。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Hwnd, Lresult, MessageNumber, Number};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Answer, Operation, Step};

use crate::dialog::text::item;
use crate::sending::SendAsk;
use crate::sending::calls::{Sending, Turn, send_message_a, send_message_w};

/// SendDlgItemMessage の引数。
pub type ItemArgs = (Hwnd, Number, MessageNumber, MessageWparam, ProcedureLparam);

macro_rules! relayed {
    ($($(#[$doc:meta])* $name:ident = $function:ident;)+) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = ItemArgs;
            type State<'a> = Sending<'a>;
            type Ask = SendAsk;
            type Next = ();

            fn start(state: Sending<'_>, (dialog, id, message, wparam, lparam): ItemArgs) -> Turn {
                match item(state.windows, &state.strays, dialog, id, 0)? {
                    Ok(child) => $function(state, (child, message, wparam, lparam)),
                    Err(answer) => Ok(Step::Done(answer)),
                }
            }

            fn resume(_: Sending<'_>, (): (), reply: Lresult) -> Turn {
                Ok(Step::Done(Answer::new(reply.0)))
            }
        }
    )+};
}

relayed! {
    /// `SendDlgItemMessageA(dialog, id, message, wparam, lparam)`。
    ///
    /// # 契約
    /// - 拒む: SendMessageA の拒むもの
    /// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(the_child_with_the_number_receives_the_message) @test(sake::guests dialog::the_default_host_matches_windows)
    SendDlgItemMessageA = send_message_a;
    /// `SendDlgItemMessageW(dialog, id, message, wparam, lparam)`。
    ///
    /// # 契約
    /// - 拒む: SendMessageW の拒むもの
    /// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dlgtextw::the_default_host_matches_windows)
    SendDlgItemMessageW = send_message_w;
}
