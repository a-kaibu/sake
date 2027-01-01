//! GetProcAddress の表の DLL の
//! 結果の決め方 (`lookup`)、DisableThreadLibraryCalls の答え (`thread_calls_answer`) の性質。ゲストの名前の読み込み、
//! ハンドルの作り方、export の表そのものと Windows 実機との照合は guest/loadexw.c・guest/exports.c・
//! guest/dynamic.c・guest/sysmisc.c の縦断試験。

use sake::win::kernel32::library::{Unloaded, unloaded};
use crate::dynamic::HandleKind;
use crate::dynamic::Lookup;
use crate::dynamic::ThreadCalls;
use crate::dynamic::lookup;
use crate::dynamic::thread_calls_answer;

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

/// GetModuleHandle は読み込んでいない DLL を、読み込んだ表の DLL が測った組のときだけ無いと答える。
#[kani::proof]
#[kani::unwind(1)]
fn module_lookup_decisions() {
    let only: bool = kani::any();
    assert_eq!(unloaded(only) == Unloaded::Absent, only);
}

