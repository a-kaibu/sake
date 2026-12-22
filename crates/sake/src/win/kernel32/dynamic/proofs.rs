//! LoadLibraryExW の旗と道の最後のエラー (`search_system32`・`Route::after`。測った名前の表は単体試験)、GetProcAddress の表の DLL の
//! 結果の決め方 (`lookup`)、DisableThreadLibraryCalls の答え (`thread_calls_answer`) の性質。ゲストの名前の読み込み、
//! ハンドルの作り方、export の表そのものと Windows 実機との照合は guest/loadexw.c・guest/exports.c・
//! guest/dynamic.c・guest/sysmisc.c の縦断試験。

use super::routes::{After, LOAD_LIBRARY_SEARCH_SYSTEM32, Route, search_system32};
use super::{HandleKind, Lookup, ThreadCalls, lookup, thread_calls_answer};
use crate::win::error::WinError;
use super::{PathSource, TablePath, path_source};
use crate::win::kernel32::library::{Unloaded, unloaded};

fn any_after() -> After {
    match kani::any::<u8>() % 3 {
        0 => After::Keep,
        1 => After::Set(WinError::any(kani::any())),
        _ => After::Unmeasured,
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn load_ex_routes() {
    let flags: u32 = kani::any();
    match search_system32(flags) {
        Some(system32) => assert_eq!(system32, flags == LOAD_LIBRARY_SEARCH_SYSTEM32),
        None => assert!(flags != 0 && flags != LOAD_LIBRARY_SEARCH_SYSTEM32),
    }
    // 旗ごとの最後のエラーは、その旗の欄。
    let route = Route { name: "", target: "", system32: any_after(), plain: any_after() };
    assert_eq!(route.after(true), route.system32);
    assert_eq!(route.after(false), route.plain);
}

/// 読み込んだ後の最後のエラー: 変えないものはどちらでも変えず、決まった値はどちらでもその値、他の DLL による DLL は
/// それがまだのときだけその値。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn load_error_with_user32() {
    use crate::win::api::{AfterLoad, Dll};
    let loaded: bool = kani::any();
    let value = WinError::any(kani::any());
    assert!(AfterLoad::Kept.error(loaded).is_none());
    assert_eq!(AfterLoad::Set(value).error(loaded), Some(value));
    assert_eq!(AfterLoad::D3DX9.error(loaded), if loaded { None } else { Some(WinError::SXS_KEY_NOT_FOUND) });
    assert_eq!(AfterLoad::Unless(Dll::D3d12, value).error(loaded), if loaded { None } else { Some(value) });
    assert_eq!(AfterLoad::Unless(Dll::D3d12, value).companion(), Some(Dll::D3d12));
    assert!(AfterLoad::Kept.companion().is_none() && AfterLoad::Set(value).companion().is_none());
}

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
    assert_eq!(super::paths::system32_shaped(&text), !(separated || spoiled));
}

/// 完全な名前で初めて読み込むときの最後のエラーは、version と usp10 は変えず、user32 は ERROR_SXS_KEY_NOT_FOUND、他の 7 バイトまでの名前は
/// 測っていない。
#[kani::proof]
#[kani::unwind(10)]
fn full_name_fresh_errors() {
    use super::fullname::{FreshError, full_name_fresh};
    use crate::win::error::WinError;
    assert_eq!(full_name_fresh("version"), FreshError::Kept);
    assert_eq!(full_name_fresh("usp10"), FreshError::Kept);
    assert_eq!(full_name_fresh("user32"), FreshError::Set(WinError::SXS_KEY_NOT_FOUND));
    let bytes: [u8; 7] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let Ok(stem) = core::str::from_utf8(&bytes[..len]) else { return };
    let got = full_name_fresh(stem);
    if stem != "version" && stem != "usp10" && stem != "user32" {
        assert_eq!(got, FreshError::Unmeasured);
    }
}

/// クラスだけの DLL の手放しの規則: 最後の読み込みはいつも止め、数えた DLL は読み込んだクラスだけの DLL があって import に無い
/// ときだけ止め、実行ファイルが import する DLL と数えていない DLL は止めない。
#[kani::proof]
#[kani::unwind(1)]
fn class_dll_release_rule() {
    use super::Release;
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

/// 放せるのは、数が残るか import に書かれた DLL だけ。数は一つ減り、0 より下がらない。
#[kani::proof]
#[kani::unwind(1)]
fn release_counts_down() {
    let (loads, imported): (u32, bool) = (kani::any(), kani::any());
    match super::counts::after_release(loads, imported) {
        None => assert!(loads == 0 && !imported),
        Some(left) => assert!((loads != 0 || imported) && left == if loads == 0 { 0 } else { loads - 1 }),
    }
}

/// ローダの錠: 空いているか自分が持つときだけ入れ、深さは一つ増える。他のスレッドが持つときと、あふれるときは入らない。
#[kani::proof]
#[kani::unwind(1)]
fn loader_lock_depth() {
    let (depth, mine): (u32, bool) = (kani::any(), kani::any());
    match super::lock::entered(depth, mine) {
        Some(next) => assert!((depth == 0 || mine) && next - 1 == depth),
        None => assert!((depth != 0 && !mine) || depth == u32::MAX),
    }
}

/// GetModuleHandleExW の数え方: 外れない DLL は何も変わらず、数えるなら一つ増え、あふれるときだけ断る。留めれば数はそのままで外れない。
#[kani::proof]
#[kani::unwind(1)]
fn plug_counts() {
    use crate::win::kernel32::library::Counting;
    let (loads, pinned): (u32, bool) = (kani::any(), kani::any());
    assert_eq!(super::plug::counted(loads, pinned, Counting::Unchanged), Some((loads, pinned)));
    assert_eq!(super::plug::counted(loads, pinned, Counting::Pinned), Some((loads, true)));
    match super::plug::counted(loads, pinned, Counting::Added) {
        Some((after, still)) => assert!(still == pinned && u64::from(after) == u64::from(loads) + u64::from(!pinned)),
        None => assert!(loads == u32::MAX && !pinned),
    }
}
