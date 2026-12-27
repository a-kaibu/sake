//! 取り出したメッセージの行き先 ([`super`])。

use sake::win::portable::MsgAt;
use sake_save::Save;

use crate::Hwnd;

/// 取り出したメッセージの渡し先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Out {
    /// ゲストの MSG。
    Guest(MsgAt),
    /// モーダルのダイアログのメッセージの輪 ([`crate::dialog::modal`])。
    Dialog(Hwnd),
    /// 開いたメニューの追跡の輪 ([`crate::menu::tracking`])。
    Menu,
    /// ボタンが離れるのを待つ一覧の輪 ([`crate::inherited::listview`])。
    Press(Hwnd),
}
