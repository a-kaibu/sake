//! sake の C のランタイム (guest/crt/) だけが呼ぶ関数 (モジュール `sake`)。
//!
//! C のランタイムは普通の DLL としてゲストの中で動くので、扱わない使い方に出会っても自分では実行を
//! 止められない。そのときは `CrtUnsupported(関数, 使い方)` を呼び、[`CrtUnsupported`] が知っている同じ組の文字で止める
//! (ゲストへ推測した値を返さない)。C の側が渡す組は、どれも知っている組でなければならない。

use sake::win::api::{Api, api};
use sake::win::kernel32::seh::raising;
use sake::win::kernel32::slot_owner::slot_owner;
use sake::win::step::guest;

use sake::win::kernel32::{park::benches, sync::critical};
use sake_kernel32_core::{critical::calls::{SectionWait, section_wake}, wait::park::{ParkWait, park_enter, park_matching, park_wake}};
use sake_kernel32_core::exception::raising::{RaiseStatus, ReportFailure};
use sake_kernel32_core::runtime::CrtUnsupported;
use sake_kernel32_core::thread::leaving::Leaves;
use sake_kernel32_core::thread::tls::calls::tls_expand;
use sake_kernel32_core::wait::calls::pool::wait_refusal;
use crate::leaving::Leavings;
use crate::wait::lookup;

sake::win::leaf::leaf!(Sake);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// C のランタイムと sake の kernelbase.dll (guest/crt/kernelbase.c) だけが呼ぶ関数と、x64 のプログラムの FlsGetValue・FlsSetValue (値が 64 ビット)。user32 に
/// 頼む口は user32 の crate の `host`。
pub static APIS: [Api; 11] = [
    api!(Sake, "CrtUnsupported", step(guest, via Leavings) Leaves<CrtUnsupported>),
    api!(Sake, "SectionWait", step(critical) SectionWait),
    api!(Sake, "SectionWake", pure(critical) section_wake),
    api!(Sake, "ParkEnter", pure(benches) park_enter),
    api!(Sake, "ParkMatching", pure(benches) park_matching),
    api!(Sake, "ParkWait", step(benches) ParkWait),
    api!(Sake, "ParkWake", pure(benches) park_wake),
    api!(Sake, "RaiseStatus", step(raising, via Leavings) Leaves<RaiseStatus>),
    api!(Sake, "ReportFailure", step(raising, via Leavings) Leaves<ReportFailure>),
    api!(Sake, "TlsExpand", pure(slot_owner) tls_expand),
    api!(Sake, "WaitRefusal", narrow pure(lookup) wait_refusal),
];
