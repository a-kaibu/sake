//! 取り出したメッセージの行き先 ([`super`])。

use sake::win::portable::MsgAt;
use sake_save::Save;

use crate::Hwnd;

/// 取り出したメッセージの渡し先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Out {
    /// ゲストの MSG。
    #[save(1)]
    Guest(#[save(1)] MsgAt),
    /// モーダルのダイアログのメッセージの輪 ([`crate::dialog::modal`])。
    #[save(2)]
    Dialog(#[save(1)] Hwnd),
    /// 開いたメニューの追跡の輪 ([`crate::menu::tracking`])。
    #[save(3)]
    Menu,
    /// ボタンが離れるのを待つ一覧の輪 ([`crate::inherited::listview`])。
    #[save(4)]
    Press(#[save(1)] Hwnd),
}
