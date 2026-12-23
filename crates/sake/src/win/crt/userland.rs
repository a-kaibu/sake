//! sake の kernelbase.dll (guest/crt/kernelbase.c、ゲストの中で動くユーザーモードの関数) だけが呼ぶ口と、sake が作るシステムのコントロールの手続きの入口。
//! 処理はそれぞれの DLL の状態 (クリティカルセクションの合図・TLS の追加の欄・メッセージの列・システムのコントロール) を使うので、
//! kernel32・user32 の側にある。

use crate::win::api::{Api, api};
use crate::win::comctl32::flat::flat_proc;
use crate::win::kernel32::park::{park_enter, park_matching, park_wait, park_wake};
use crate::win::kernel32::seh::unwind::{raise_status, report_failure};
use crate::win::kernel32::slots::tls_expand;
use crate::win::kernel32::sync::{section_wait, section_wake};
use crate::win::kernel32::wait::wait_refusal;
use crate::win::user32::control::control_proc;
use crate::win::user32::derived::combo::combo_proc;
use crate::win::user32::derived::tab::tab_proc;
use crate::win::user32::msg::peek_message;
use crate::win::user32::page::{page_close, page_load, page_open};

/// kernelbase.dll だけが呼ぶ関数と、システムのコントロール (Static・Button など) のウィンドウの手続きの入口 (ControlProc、引き継いだクラスの
/// ウィンドウも受ける ComboBoxProc・TabProc と、一行の Edit の手続きを GetWindowLongA で読んだときの EditProcA) と、comctl32 の平らなスクロールバーがウィンドウの手続きに差し替える入口 (FlatProc) と、WebBrowser の部品
/// (guest/crt/sakeweb.c) が HTML の描画をランタイムの側へ任せる口 (PageOpen・PageLoad・PageClose)。
pub static APIS: [Api; 19] = [
    api!(Sake, "SectionWait", section_wait),
    api!(Sake, "SectionWake", section_wake),
    api!(Sake, "ParkEnter", park_enter),
    api!(Sake, "ParkMatching", park_matching),
    api!(Sake, "ParkWait", park_wait),
    api!(Sake, "ParkWake", park_wake),
    api!(Sake, "RaiseStatus", raise_status),
    api!(Sake, "ReportFailure", report_failure),
    api!(Sake, "TlsExpand", tls_expand),
    api!(Sake, "WaitRefusal", wait_refusal),
    api!(Sake, "PeekMessageHost", peek_message, crate::win::api::FirstUse::CALLED),
    api!(Sake, "ControlProc", control_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "ComboBoxProc", combo_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "FlatProc", flat_proc, crate::win::api::FirstUse::UNMEASURED),
    api!(Sake, "TabProc", tab_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "EditProcA", control_proc, crate::win::api::FirstUse::UNMEASURED),
    api!(Sake, "PageOpen", page_open),
    api!(Sake, "PageLoad", page_load),
    api!(Sake, "PageClose", page_close),
];
