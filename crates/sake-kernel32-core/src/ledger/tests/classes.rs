//! クラスだけの DLL の数え方の試験。

use proptest::prelude::*;

use crate::cases::Kernel32Case;
use crate::ledger::Ledger;
use crate::ledger::classes::CLASS_DLLS;
use crate::ledger::deeds::Deeds;

/// `stem` を名前で `times` 回読み込む。
fn load(ledger: &mut Ledger, stem: &str, times: u32) {
    for _ in 0..times {
        assert_eq!(ledger.count(stem, Some(String::from("path"))), Ok(()), "{stem}");
    }
}

/// riched32 と riched20 の最後の読み込みと、riched32 が読み込まれている間の riched20 を放すのは測っていない。二つ
/// 読み込んだ一つ目、読み込んでいない DLL、実行ファイルが import する DLL、他の DLL は放せる。
#[test]
fn class_dll_release_is_refused_only_where_unmeasured() {
    let check = |riched32: u32, riched20: u32, comctl32: bool, refused: &[&str], companion: bool| {
        let mut ledger = Ledger::default();
        if comctl32 {
            ledger.import("comctl32", "comctl32.dll");
        }
        for (stem, loads) in [("riched32", riched32), ("riched20", riched20), ("winmm", 1), ("comctl32", 1)] {
            ledger.rows.entry(stem.to_owned()).or_default().loads = loads;
        }
        for stem in ["riched32", "riched20", "winmm", "comctl32"] {
            let got = ledger.clone().release(stem, Deeds::NONE);
            assert_eq!(got == Err(Kernel32Case::ClassDllRelease), refused.contains(&stem), "{riched32} {riched20} {stem} {got:?}");
        }
        assert_eq!(ledger.class_companion("riched20"), companion);
        assert!(!ledger.class_companion("riched32"));
    };
    check(1, 1, false, &["riched32", "riched20", "comctl32"], true);
    // 実行ファイルが import する comctl32 は riched32 の後でも放せる (体験版 2061 の FreeLibrary)。
    check(1, 1, true, &["riched32", "riched20"], true);
    check(2, 1, true, &["riched20"], true);
    check(0, 1, true, &["riched20"], false);
    check(0, 2, true, &[], false);
}

proptest! {
    /// 測っていない DLL が一つも無ければ、読み込んでいない DLL は無いと言える。クラスだけの DLL の後は、使った組が無いと測った名前だけ
    /// 無いと言え、測っていない DLL を後から読み込むと、もう言えない。
    #[test]
    fn absence_needs_a_measured_set(class in proptest::sample::select(&CLASS_DLLS[..]), at in any::<proptest::sample::Index>(), kept in any::<bool>()) {
        let set = at.get(class.sets);
        let mut ledger = Ledger::default();
        if kept {
            ledger.import("user32", "user32.dll");
        }
        prop_assert!(ledger.unloaded_is_absent("ole32") && !ledger.class_dll_may_load("ole32") && !ledger.class_dll_runtime("msvcrt"));
        prop_assert_eq!((ledger.first_load_in_windows("combase"), ledger.first_load_in_windows("kernel32")), (Some(true), Some(false)));
        for import in set.imports {
            ledger.rows.entry((*import).to_owned()).or_default().loads = 1;
        }
        load(&mut ledger, class.name, 1);
        for absent in set.absent {
            prop_assert!(ledger.unloaded_is_absent(absent) && !ledger.class_dll_may_load(absent), "{} {}", class.name, absent);
        }
        for loaded in class.loads.iter().copied().flatten().chain(set.extra) {
            prop_assert!(ledger.loaded(loaded) && ledger.class_companion(loaded) && !ledger.class_dll_may_load(loaded), "{} {}", class.name, loaded);
        }
        prop_assert!(class.runtimes.iter().all(|runtime| ledger.class_dll_runtime(runtime)));
        prop_assert!(ledger.class_dll_may_load("avifil32") && !ledger.unloaded_is_absent("avifil32"));
        ledger.import("avifil32", "avifil32.dll");
        prop_assert!(set.absent.iter().all(|absent| !ledger.unloaded_is_absent(absent)));
        prop_assert_eq!(ledger.first_load_in_windows("d3d12"), None);
    }
}
