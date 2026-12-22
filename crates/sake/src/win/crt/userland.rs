//! sake の kernelbase.dll (guest/crt/kernelbase.c、ゲストの中で動くユーザーモードの関数) だけが呼ぶ口と、sake が作るシステムのコントロールの手続きの入口。
//! 処理はそれぞれの DLL の状態 (クリティカルセクションの合図・TLS の追加の欄・メッセージの列・システムのコントロール) を使うので、
//! kernel32・user32 の側にある。

use crate::win::api::{Api, api};
use crate::win::kernel32::slots::tls_expand;
use crate::win::kernel32::sync::{section_wait, section_wake};
use crate::win::user32::control::control_proc;
use crate::win::user32::msg::peek_message;
use crate::win::user32::page::{page_close, page_load, page_open};

/// kernelbase.dll だけが呼ぶ関数と、システムのコントロール (Static・Button など) のウィンドウの手続きの入口 (ControlProc) と、
/// WebBrowser の部品 (guest/crt/sakeweb.c) が HTML の描画をランタイムの側へ任せる口 (PageOpen・PageLoad・PageClose)。
pub static APIS: [Api; 8] = [
    api!(Sake, "SectionWait", section_wait),
    api!(Sake, "SectionWake", section_wake),
    api!(Sake, "TlsExpand", tls_expand),
    api!(Sake, "PeekMessageHost", peek_message, crate::win::api::FirstUse::CALLED),
    api!(Sake, "ControlProc", control_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "PageOpen", page_open),
    api!(Sake, "PageLoad", page_load),
    api!(Sake, "PageClose", page_close),
];
