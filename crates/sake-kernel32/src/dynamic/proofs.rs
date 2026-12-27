//! LoadLibraryExW の旗と初めての読み込みの最後のエラー (`measured_flags`・`first_load`。測った名前の表は単体試験)、GetProcAddress の表の DLL の
//! 結果の決め方 (`lookup`)、DisableThreadLibraryCalls の答え (`thread_calls_answer`) の性質。ゲストの名前の読み込み、
//! ハンドルの作り方、export の表そのものと Windows 実機との照合は guest/loadexw.c・guest/exports.c・
//! guest/dynamic.c・guest/sysmisc.c の縦断試験。

use sake::win::kernel32::dynamic::TablePath;
use sake::win::kernel32::library::{Unloaded, unloaded};
use crate::dynamic::paths::{PathSource, path_source};
use crate::dynamic::paths::Release;
use crate::dynamic::routes::First;
use crate::dynamic::routes::LOAD_LIBRARY_SEARCH_SYSTEM32;
use crate::dynamic::routes::first_load;
use crate::dynamic::routes::measured_flags;
use crate::dynamic::HandleKind;
use crate::dynamic::Lookup;
use crate::dynamic::ThreadCalls;
use crate::dynamic::lookup;
use crate::dynamic::thread_calls_answer;
use sake::win::error::WinError;

/// `bytes` の初めの任意の長さの名前 (UTF-8 でなければ無し)。
fn short_name<const N: usize>(bytes: &[u8; N]) -> Option<&str> {
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    core::str::from_utf8(&bytes[..len]).ok()
}

/// 旗は 0 と 0x800 だけを受け取り、8 バイトまでの行き先の名前は combase・comctl32・d2d1・d3d11・dwmapi・dwrite・user32・uxtheme・wintrust だけが初めての読み込みで最後のエラーを変える。
#[kani::proof]
#[kani::unwind(10)]
fn load_ex_routes() {
    let flags: u32 = kani::any();
    assert_eq!(measured_flags(flags), flags == 0 || flags == LOAD_LIBRARY_SEARCH_SYSTEM32);
    let bytes: [u8; 8] = kani::any();
    let Some(target) = short_name(&bytes) else { return };
    let first = first_load(target);
    assert_eq!(first == First::Set(WinError::FILE_NOT_FOUND), matches!(target, "combase" | "dwmapi"));
    assert_eq!(first == First::Set(WinError::SXS_KEY_NOT_FOUND), target == "user32");
    assert_eq!(first == First::Set(WinError::SUCCESS), matches!(target, "d2d1" | "d3d11" | "uxtheme" | "wintrust"));
    assert_eq!(first == First::Set(WinError::MOD_NOT_FOUND), target == "comctl32");
    assert_eq!(first == First::Set(WinError::INSUFFICIENT_BUFFER), target == "dwrite");
    assert!(first == First::Keep || matches!(target, "combase" | "comctl32" | "d2d1" | "d3d11" | "dwmapi" | "dwrite" | "user32" | "uxtheme" | "wintrust"));
}

/// 範囲: lookup の export の有無 (3 通り) と任意の互換層の関数の有無。
#[kani::proof]
#[kani::unwind(1)]
fn proc_lookup_decision() {
    let exported: Option<bool> = kani::any();
    // 互換層の関数は任意の値で表す (結果はそれをそのまま運ぶ)。
    let spec: Option<u8> = kani::any();
    match lookup(exported, spec) {
        Lookup::Api(found) => {
            assert_eq!(exported, Some(true));
            assert_eq!(spec, Some(found));
        }
        Lookup::Missing => assert!(exported == Some(true) && spec.is_none()),
        Lookup::Absent => assert_eq!(exported, Some(false)),
        Lookup::Unmeasured => assert!(exported.is_none()),
    }
}

/// 範囲: thread_calls_answer のハンドルの種類の 5 つの印の全 32 通り。
#[kani::proof]
#[kani::unwind(1)]
fn thread_calls_decision() {
    let kind = HandleKind { null: kani::any(), exe: kani::any(), exe_tls: kani::any(), guest: kani::any(), loaded_table: kani::any() };
    let answer = thread_calls_answer(kind);
    match answer {
        ThreadCalls::Unmeasured => assert!(kind.exe && kind.exe_tls),
        ThreadCalls::Done => assert!((kind.exe && !kind.exe_tls) || (!kind.exe && !kind.guest && !kind.null && kind.loaded_table)),
        ThreadCalls::StopGuest => assert!(!kind.exe && kind.guest),
        ThreadCalls::NotFound => assert!(!kind.exe && !kind.guest && (kind.null || !kind.loaded_table)),
    }
}

/// `C:\Windows\system32\` (区切りと大文字と小文字はどれでも) に区切りの無い 2 バイトの名前を足した形だけが真、名前に区切りが
/// あるか前の部分の一文字が違えば偽。
#[kani::proof]
#[kani::unwind(24)]
fn system32_file_names() {
    let mut text = *b"C:\\Windows\\system32\\ab";
    let name: [u8; 2] = kani::any();
    text[20..].copy_from_slice(&name);
    if kani::any() {
        text[2] = b'/';
        text[1] = b':';
        text[3] = b'w';
    }
    let position: usize = kani::any();
    kani::assume(position < 20);
    let spoil: bool = kani::any();
    let original = text[position];
    if spoil {
        text[position] = b'#';
    }
    let separated = name.iter().any(|byte| matches!(byte, b'\\' | b'/'));
    let spoiled = spoil && original != b'#';
    assert_eq!(crate::dynamic::paths::system32_shaped(&text), !(separated || spoiled));
}

/// 完全な名前で初めて読み込むときの最後のエラーは、sfc と version と usp10 は変えず、user32 は ERROR_SXS_KEY_NOT_FOUND、他の 7 バイトまでの名前は
/// 測っていない。
#[kani::proof]
#[kani::unwind(10)]
fn full_name_fresh_errors() {
    use crate::dynamic::fullname::{FreshError, full_name_fresh};
    use sake::win::error::WinError;
    assert_eq!(full_name_fresh("version"), FreshError::Kept);
    assert_eq!(full_name_fresh("usp10"), FreshError::Kept);
    assert_eq!(full_name_fresh("sfc"), FreshError::Kept);
    assert_eq!(full_name_fresh("user32"), FreshError::Set(WinError::SXS_KEY_NOT_FOUND));
    let bytes: [u8; 7] = kani::any();
    let Some(stem) = short_name(&bytes) else { return };
    let got = full_name_fresh(stem);
    if stem != "version" && stem != "usp10" && stem != "sfc" && stem != "user32" {
        assert_eq!(got, FreshError::Unmeasured);
    }
}

/// 放せるのは、数が残るか import に書かれた DLL だけ。数は一つ減り、0 より下がらない。
#[kani::proof]
#[kani::unwind(1)]
fn release_counts_down() {
    let (loads, imported): (u32, bool) = (kani::any(), kani::any());
    match crate::dynamic::counts::after_release(loads, imported) {
        None => assert!(loads == 0 && !imported),
        Some(left) => assert!((loads != 0 || imported) && left == if loads == 0 { 0 } else { loads - 1 }),
    }
}

/// GetModuleHandleExW の数え方: 外れない DLL は何も変わらず、数えるなら一つ増え、あふれるときだけ断る。留めれば数はそのままで外れない。
#[kani::proof]
#[kani::unwind(1)]
fn plug_counts() {
    use crate::library::Counting;
    let (loads, pinned): (u32, bool) = (kani::any(), kani::any());
    assert_eq!(crate::dynamic::plug::counted(loads, pinned, Counting::Unchanged), Some((loads, pinned)));
    assert_eq!(crate::dynamic::plug::counted(loads, pinned, Counting::Pinned), Some((loads, true)));
    match crate::dynamic::plug::counted(loads, pinned, Counting::Added) {
        Some((after, still)) => assert!(still == pinned && u64::from(after) == u64::from(loads) + u64::from(!pinned)),
        None => assert!(loads == u32::MAX && !pinned),
    }
}

/// GetModuleFileNameA はゲストのイメージのパスを先に使い、表の DLL のパスは測ったものだけを書く。GetModuleHandle は読み込んで
/// いない DLL を、読み込んだ表の DLL が測った組のときだけ無いと答える。
#[kani::proof]
#[kani::unwind(1)]
fn module_lookup_decisions() {
    let image: bool = kani::any();
    let table = match kani::any::<u8>() % 3 {
        0 => TablePath::Known("C:"),
        1 => TablePath::Unmeasured,
        _ => TablePath::NotTable,
    };
    let source = path_source(image, table);
    match source {
        PathSource::Image => assert!(image),
        PathSource::Table => assert!(!image && matches!(table, TablePath::Known(_))),
        PathSource::Unmeasured => assert!(!image && table == TablePath::Unmeasured),
        PathSource::Missing => assert!(!image && table == TablePath::NotTable),
    }
    let only: bool = kani::any();
    assert_eq!(unloaded(only) == Unloaded::Absent, only);
}

/// クラスだけの DLL の手放しの規則: 最後の読み込みはいつも止め、数えた DLL は読み込んだクラスだけの DLL があって import に無い
/// ときだけ止め、実行ファイルが import する DLL と数えていない DLL は止めない。
#[kani::proof]
#[kani::unwind(1)]
fn class_dll_release_rule() {
    let (last, counted, loaded, imported): (bool, bool, bool, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    let refused = Release { class_last: last, counted, class_loaded: loaded, imported }.refused();
    if last {
        assert!(refused);
    }
    if !last && (imported || !counted || !loaded) {
        assert!(!refused);
    }
    if counted && loaded && !imported {
        assert!(refused);
    }
}
