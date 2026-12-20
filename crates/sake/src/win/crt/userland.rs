//! sake の kernelbase.dll (guest/crt/kernelbase.c、ゲストの中で動くユーザーモードの kernel32 の関数) だけが呼ぶ口。
//! 処理は kernel32 の状態 (クリティカルセクションの合図・TLS の追加の欄) を使うので、kernel32 の側にある。

use crate::win::api::{Api, api};
use crate::win::kernel32::slots::tls_expand;
use crate::win::kernel32::sync::{section_wait, section_wake};

/// kernelbase.dll だけが呼ぶ関数。
pub static APIS: [Api; 3] = [
    api!(Sake, "SectionWait", section_wait),
    api!(Sake, "SectionWake", section_wake),
    api!(Sake, "TlsExpand", tls_expand),
];
