//! sake の kernelbase.dll (guest/crt/kernelbase.c、ゲストの中で動くユーザーモードの関数) だけが呼ぶ口。
//! 処理は kernel32 の状態 (クリティカルセクションの合図・TLS の追加の欄) を使うので、kernel32 の側にある。user32 に頼む口は
//! user32 の crate の `host`。

use crate::win::api::{Api, api};
use crate::win::kernel32::fls::{fls_load, fls_peek, fls_store};
use crate::win::kernel32::park::{park_enter, park_matching, park_wait, park_wake};
use crate::win::kernel32::seh::unwind::{raise_status, report_failure};
use crate::win::kernel32::slots::tls_expand;
use crate::win::kernel32::sync::{section_wait, section_wake};
use crate::win::kernel32::wait::wait_refusal;

/// kernelbase.dll だけが呼ぶ関数と、x64 のプログラムの FlsGetValue・FlsSetValue (値が 64 ビット)。
pub static APIS: [Api; 13] = [
    api!(Sake, "SectionWait", section_wait),
    api!(Sake, "SectionWake", section_wake),
    api!(Sake, "ParkEnter", park_enter),
    api!(Sake, "ParkMatching", park_matching),
    api!(Sake, "ParkWait", park_wait),
    api!(Sake, "ParkWake", park_wake),
    api!(Sake, "RaiseStatus", raise_status),
    api!(Sake, "ReportFailure", report_failure),
    api!(Sake, "TlsExpand", tls_expand),
    api!(Sake, "FlsLoad", fls_load),
    api!(Sake, "FlsPeek", fls_peek),
    api!(Sake, "FlsStore", fls_store),
    api!(Sake, "WaitRefusal", wait_refusal),
];
