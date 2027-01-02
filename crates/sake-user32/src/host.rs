//! sake のゲストの DLL だけが user32 に頼む口 (guest/sakeuser32.def) と、sake が作るシステムのコントロールの手続きの入口。状態は user32 のもの。

use sake::win::api::Api;
use crate::frame::FirstUse;

use super::control::control_proc;
use super::derived::{button_proc, combo_box_proc, edit_proc, list_box_proc, progress_proc, rich_edit_20_proc, rich_edit_proc, static_proc};
use super::inherited::listview::{header_proc, listview_proc};
use super::inherited::tab::tab_proc;
use super::page::{page_close, page_load, page_open};
use super::dialog::{finish_dialog, sheet_dialog};
use super::validate::erase_again;

sake::win::leaf::leaf!(Sakeuser32);

/// 関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// ゲストの kernelbase.dll の PeekMessageA の遅い道、システムのコントロール (Edit など) のウィンドウの手続きの入口 (ControlProc、引き継いだクラスの
/// ウィンドウも受ける RichEditProc・RichEdit20AProc・ListBoxProc・ButtonProc・StaticProc・EditProc・ComboBoxProc・ProgressProc・TabProc・ListViewProc・HeaderProc と、一行の Edit の
/// 手続きを GetWindowLongA で読んだときの EditProcA)、WebBrowser の部品 (guest/crt/sakeweb.c) が HTML の描画をランタイムの側へ任せる口
/// (PageOpen・PageLoad・PageClose)、comctl32 のプロパティシートが閉じるモーダルのダイアログに印を付ける口 (FinishDialog)。
static APIS: [Api; 20] = [
    row!(Sakeuser32, "PeekMessageHost", step(super::msg::looking) sake_user32_core::retrieving::PeekMessage, FirstUse::CALLED),
    row!(Sakeuser32, "ControlProc", control_proc, FirstUse::BOTH),
    row!(Sakeuser32, "RichEditProc", rich_edit_proc, FirstUse::BOTH),
    row!(Sakeuser32, "RichEdit20AProc", rich_edit_20_proc, FirstUse::BOTH),
    row!(Sakeuser32, "ListBoxProc", list_box_proc, FirstUse::BOTH),
    row!(Sakeuser32, "ButtonProc", button_proc, FirstUse::BOTH),
    row!(Sakeuser32, "StaticProc", static_proc, FirstUse::BOTH),
    row!(Sakeuser32, "EditProc", edit_proc, FirstUse::BOTH),
    row!(Sakeuser32, "ComboBoxProc", combo_box_proc, FirstUse::BOTH),
    row!(Sakeuser32, "ProgressProc", progress_proc, FirstUse::BOTH),
    row!(Sakeuser32, "TabProc", tab_proc, FirstUse::BOTH),
    row!(Sakeuser32, "ListViewProc", listview_proc, FirstUse::BOTH),
    row!(Sakeuser32, "HeaderProc", header_proc, FirstUse::BOTH),
    row!(Sakeuser32, "EditProcA", control_proc, FirstUse::UNMEASURED),
    row!(Sakeuser32, "PageOpen", page_open),
    row!(Sakeuser32, "FinishDialog", finish_dialog),
    row!(Sakeuser32, "SheetDialog", sheet_dialog),
    row!(Sakeuser32, "EraseAgain", erase_again),
    row!(Sakeuser32, "PageLoad", page_load),
    row!(Sakeuser32, "PageClose", page_close),
];
