//! LoadLibraryExW の旗と初めての読み込みの最後のエラー (`measured_flags`・`first_load`。測った名前の表は単体試験)、GetProcAddress の表の DLL の
//! 結果の決め方 (`lookup`)、DisableThreadLibraryCalls の答え (`thread_calls_answer`) の性質。ゲストの名前の読み込み、
//! ハンドルの作り方、export の表そのものと Windows 実機との照合は guest/loadexw.c・guest/exports.c・
//! guest/dynamic.c・guest/sysmisc.c の縦断試験。

use super::{PathSource, TablePath, path_source};
use crate::win::kernel32::library::{Unloaded, unloaded};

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

