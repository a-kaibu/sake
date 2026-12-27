//! メッセージを配った者と、手続きが戻った後の続き ([`super`])。

use sake::win::callback::Then;
use sake_save::Save;

use crate::dialog::DialogStep;
use crate::seq::Done;
use crate::then::UserThen;
use crate::{Encoding, Hwnd};

/// メッセージを配った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Dispatcher {
    /// ゲストの DispatchMessageA か DispatchMessageW。
    #[save(1)]
    Guest(#[save(1)] Encoding),
    /// モーダルのダイアログのメッセージの輪。
    #[save(2)]
    Dialog(#[save(1)] Hwnd),
    /// 開いたメニューの追跡の輪。
    #[save(3)]
    Menu,
    /// ボタンが離れるのを待つ一覧の輪。
    #[save(4)]
    Press(#[save(1)] Hwnd),
}

impl Dispatcher {
    /// WM_PAINT でないメッセージの手続きが戻った後の続き。
    ///
    /// # 契約
    /// - 後: DispatchMessage は手続きの結果を返し、ダイアログの輪は次のメッセージへ進む @test(sake::guests dxmenu::the_default_host_matches_windows)
    pub(crate) fn then(self) -> Then {
        match self {
            Dispatcher::Guest(_) => Then::Result,
            Dispatcher::Dialog(hwnd) => UserThen::Dialog { hwnd, step: DialogStep::Dispatched }.then(),
            Dispatcher::Menu => UserThen::MenuLoop.then(),
            Dispatcher::Press(hwnd) => UserThen::PressLoop(hwnd).then(),
        }
    }

    /// 配る関数の文字種。
    ///
    /// # 契約
    /// - 後: ゲストが呼んだ関数の文字種。ダイアログの輪 (DialogBoxParamA) は ANSI @test(sake::guests msgwide::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
    pub(super) const fn encoding(self) -> Encoding {
        match self {
            Dispatcher::Guest(encoding) => encoding,
            Dispatcher::Dialog(_) | Dispatcher::Menu | Dispatcher::Press(_) => Encoding::Ansi,
        }
    }

    /// WM_PAINT の手続きが `result` を返し、残った消去を送り終えた後の結果の扱い。
    ///
    /// # 契約
    /// - 後: DispatchMessage は `result` を返し、輪は次のメッセージへ進む @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests enddisp::the_default_host_matches_windows)
    pub(crate) const fn done(self, result: u32) -> Done {
        match self {
            Dispatcher::Guest(_) => Done::Value(result),
            Dispatcher::Dialog(dialog) => Done::Modal(dialog),
            Dispatcher::Menu => Done::Menu,
            Dispatcher::Press(hwnd) => Done::Press(hwnd),
        }
    }
}
