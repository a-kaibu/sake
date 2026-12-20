//! sake の kernelbase.dll (guest/crt/kernelbase.c、ゲストの中で動くユーザーモードの関数) だけが呼ぶ口。
//! 処理はそれぞれの DLL の状態 (クリティカルセクションの合図・TLS の追加の欄・メッセージの列) を使うので、
//! kernel32・user32 の側にある。

use crate::win::api::{Api, api};
use crate::win::kernel32::slots::tls_expand;
use crate::win::kernel32::sync::{section_wait, section_wake};
use crate::win::user32::msg::peek_message;

/// kernelbase.dll だけが呼ぶ関数。
pub static APIS: [Api; 4] = [
    api!(Sake, "SectionWait", section_wait),
    api!(Sake, "SectionWake", section_wake),
    api!(Sake, "TlsExpand", tls_expand),
    api!(Sake, "PeekMessageHost", peek_message, crate::win::api::FirstUse::CALLED),
];
