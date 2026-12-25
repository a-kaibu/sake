//! sake の kernelbase.dll (guest/crt/kernelbase.c、ゲストの中で動くユーザーモードの関数) と quartz.dll (guest/crt/quartz.c) だけが呼ぶ口と、sake が作るシステムのコントロールの手続きの入口。
//! 処理はそれぞれの DLL の状態 (クリティカルセクションの合図・TLS の追加の欄・メッセージの列・システムのコントロール) を使うので、
//! kernel32・user32 の側にある。

use crate::win::api::{Api, api};
use crate::win::comctl32::flat::flat_proc;
use crate::win::kernel32::fls::{fls_load, fls_store};
use crate::win::kernel32::park::{park_enter, park_matching, park_wait, park_wake};
use crate::win::kernel32::seh::unwind::{raise_status, report_failure};
use crate::win::kernel32::slots::tls_expand;
use crate::win::kernel32::sync::{section_wait, section_wake};
use crate::win::quartz::movie::{mpeg_bit_rate, mpeg_close, mpeg_decode, mpeg_draw, mpeg_end, mpeg_facts, mpeg_feed, mpeg_full, mpeg_open, mpeg_rewind, mpeg_sound, mpeg_tail, music_graph};
use crate::win::kernel32::wait::wait_refusal;
use crate::win::user32::control::control_proc;
use crate::win::user32::derived::{button_proc, combo_box_proc, edit_proc, list_box_proc, rich_edit_20_proc, rich_edit_proc, static_proc};
use crate::win::user32::inherited::tab::tab_proc;
use crate::win::user32::msg::peek_message;
use crate::win::user32::page::{page_close, page_load, page_open};

/// kernelbase.dll と quartz.dll だけが呼ぶ関数と、x64 のプログラムの FlsGetValue・FlsSetValue (値が 64 ビット)、システムのコントロール (Edit など) のウィンドウの手続きの入口 (ControlProc、引き継いだクラスの
/// ウィンドウも受ける RichEditProc・RichEdit20AProc・ListBoxProc・ButtonProc・StaticProc・EditProc・ComboBoxProc・TabProc と、一行の Edit の手続きを GetWindowLongA で読んだときの EditProcA)、comctl32 の平らなスクロールバーがウィンドウの手続きに差し替える入口 (FlatProc) と、WebBrowser の部品
/// (guest/crt/sakeweb.c) が HTML の描画をランタイムの側へ任せる口 (PageOpen・PageLoad・PageClose)。
pub static APIS: [Api; 40] = [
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
    api!(Sake, "FlsStore", fls_store),
    api!(Sake, "WaitRefusal", wait_refusal),
    api!(Sake, "PeekMessageHost", peek_message, crate::win::api::FirstUse::CALLED),
    api!(Sake, "ControlProc", control_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "RichEditProc", rich_edit_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "RichEdit20AProc", rich_edit_20_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "ListBoxProc", list_box_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "ButtonProc", button_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "StaticProc", static_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "EditProc", edit_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "ComboBoxProc", combo_box_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "FlatProc", flat_proc, crate::win::api::FirstUse::UNMEASURED),
    api!(Sake, "TabProc", tab_proc, crate::win::api::FirstUse::BOTH),
    api!(Sake, "EditProcA", control_proc, crate::win::api::FirstUse::UNMEASURED),
    api!(Sake, "PageOpen", page_open),
    api!(Sake, "PageLoad", page_load),
    api!(Sake, "PageClose", page_close),
    api!(Sake, "MusicGraph", music_graph),
    api!(Sake, "MpegOpen", mpeg_open),
    api!(Sake, "MpegClose", mpeg_close),
    api!(Sake, "MpegFeed", mpeg_feed),
    api!(Sake, "MpegEnd", mpeg_end),
    api!(Sake, "MpegTail", mpeg_tail),
    api!(Sake, "MpegRewind", mpeg_rewind),
    api!(Sake, "MpegFacts", mpeg_facts),
    api!(Sake, "MpegFull", mpeg_full),
    api!(Sake, "MpegDecode", mpeg_decode),
    api!(Sake, "MpegBitRate", mpeg_bit_rate),
    api!(Sake, "MpegDraw", mpeg_draw),
    api!(Sake, "MpegSound", mpeg_sound),
];
