//! 一緒に読み込まれる DLL の試験。

use proptest::prelude::*;
use sake_winapi::args::Hinstance;

use crate::cases::Kernel32Case;
use crate::error::WinError;
use crate::ledger::closures::{CLOSURES, closure};
use crate::ledger::deeds::{Deed, Deeds};
use crate::ledger::left::{Left, named_rule};
use crate::ledger::paths::{NAMED_DLLS, resident};
use crate::ledger::present::{Entry, STAYS};
use crate::ledger::releasing::Released;
use crate::ledger::{Ledger, forwarding};
use crate::process::info::TablePath;

/// 名前の順に並び、一緒に読み込まれる DLL の集まりは閉じている (その中の測った DLL の集まりも含む)。
#[test]
fn the_closures_are_sorted_and_name_real_modules() {
    assert!(CLOSURES.windows(2).all(|pair| matches!(pair, [(before, _), (after, _)] if before < after)));
    for &(name, loads) in CLOSURES {
        assert!(loads.windows(2).all(|pair| matches!(pair, [before, after] if before < after)), "{name}");
        assert_eq!(closure(name), Some(loads));
    }
    for deed in Deed::ALL {
        assert!(deed.loads().windows(2).all(|pair| matches!(pair, [before, after] if before < after)), "{deed:?}");
    }
}

/// 関数を作らない DLL は、どれも読み込んだ後の最後のエラーと一緒に読み込まれる DLL を測ってある。
#[test]
fn every_named_dll_has_a_rule_and_a_closure() {
    for dll in NAMED_DLLS {
        assert!(named_rule(dll.name).is_some() && closure(dll.name).is_some(), "{}", dll.name);
    }
    for known in forwarding::FORWARDING {
        assert!(closure(known.brings).is_some(), "{}", known.brings);
    }
}

/// した動作の任意の組。
fn deeds() -> impl Strategy<Value = Deeds> {
    proptest::collection::vec(proptest::sample::select(&Deed::ALL[..]), 0..4).prop_map(|done| {
        let mut deeds = Deeds::NONE;
        for deed in done {
            deeds.mark(deed);
        }
        deeds
    })
}

/// 一緒に読み込まれる DLL を測ってある、任意の DLL の組。
fn loads() -> impl Strategy<Value = Vec<&'static str>> {
    proptest::collection::vec(proptest::sample::select(CLOSURES).prop_map(|(name, _)| name), 0..5)
}

/// `stems` を名前で読み込んだ台帳。
fn ledger_of(stems: &[&str]) -> Result<Ledger, Kernel32Case> {
    let mut ledger = Ledger::default();
    for stem in stems {
        ledger.count(stem, Some(String::from("path")))?;
    }
    Ok(ledger)
}

proptest! {
    /// 一つの DLL が読み込まれているかの答えは、読み込まれている DLL の集まりと同じ。集まりが分からないのは、測っていない動作の後か、
    /// 一緒に読み込まれる DLL を測っていない DLL の後だけ。
    #[test]
    fn companions_are_the_whole_set(loads in loads(), deeds in deeds(), asked in proptest::sample::select(CLOSURES), odd in any::<bool>()) {
        let mut ledger = ledger_of(&loads).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        if odd {
            ledger.import("no_such_dll");
        }
        let present = ledger.after(deeds);
        prop_assert_eq!(present.has(asked.0), present.companion(asked.0) || ledger.loaded(asked.0));
        match present.all(core::iter::once("guest")) {
            Ok(all) => {
                prop_assert!(!odd && !deeds.done(Deed::Unmeasured));
                prop_assert!(all.contains("guest") && all.iter().all(|stem| stem == "guest" || present.companion(stem)));
                for stem in asked.1.iter().chain(&loads).chain([&asked.0]) {
                    prop_assert_eq!(all.contains(*stem), present.companion(stem), "{}", stem);
                }
            }
            Err(_) => prop_assert!(odd || deeds.done(Deed::Unmeasured) || ledger.loaded_stems().iter().any(|stem| closure(stem).is_none() && !resident(stem))),
        }
    }

    /// もう読み込まれている DLL を読み込んでも最後のエラーは変わらない。測っていない決まり方は、読み込まれていないときだけ断る。
    #[test]
    fn a_present_dll_keeps_the_last_error(loads in loads(), deeds in deeds(), (stem, _) in proptest::sample::select(CLOSURES)) {
        let ledger = ledger_of(&loads).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        let present = ledger.after(deeds);
        let there = present.companion(stem);
        for (rule, fresh) in [
            (None, Ok(Some(WinError::SUCCESS))),
            (Some(Left::Kept), Ok(None)),
            (Some(Left::Always(WinError::MOD_NOT_FOUND)), Ok(Some(WinError::MOD_NOT_FOUND))),
            (Some(Left::Unmeasured), Err(Kernel32Case::ModuleSetUnmeasured)),
        ] {
            prop_assert_eq!(present.left_by_load(stem, rule), if there { Ok(None) } else { fresh });
        }
    }

    /// 回送の DLL の名前を引き当てると、最初の一度だけ、回送先が無かったときの最後のエラーが書かれ、回送先が読み込まれる。
    #[test]
    fn a_forwarding_brings_its_target_once(known in proptest::sample::select(&forwarding::FORWARDING[..]), loads in loads()) {
        let mut ledger = ledger_of(&loads).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        prop_assert_eq!(ledger.count(known.name, Some(String::from("path"))), Ok(()));
        let there = ledger.after(Deeds::NONE).has(known.brings);
        prop_assert_eq!(ledger.resolve(known.name, Deeds::NONE), (!there).then_some(known.left));
        prop_assert!(ledger.after(Deeds::NONE).has(known.brings));
        prop_assert_eq!(ledger.pinned("user32"), known.brings == "user32" || ledger_of(&loads).is_ok_and(|before| before.pinned("user32")));
        prop_assert_eq!(ledger.resolve(known.name, Deeds::NONE), None);
    }
}

/// 覚えているパスと参照の数は読み込み方で決まる: 初めの三つと一緒に残る DLL は測ったもの、import した DLL のパスは測っておらず、名前で
/// 読み込んだ DLL は渡したパスで、もう一度読み込んでも変わらない。
#[test]
fn paths_follow_the_way_of_loading() {
    let mut ledger = Ledger::default();
    let place = |ledger: &mut Ledger, stem: &str, at: u32| {
        ledger.place(stem, Hinstance(at));
        Hinstance(at)
    };
    let kernel = place(&mut ledger, "kernel32", 0x1000);
    assert_eq!(ledger.after(Deeds::NONE).entry(kernel), Some(Entry { path: r"C:\Windows\System32\KERNEL32.DLL", usage: STAYS }));
    ledger.import("winmm");
    let winmm = place(&mut ledger, "winmm", 0x2000);
    assert_eq!((ledger.after(Deeds::NONE).path(winmm), ledger.after(Deeds::NONE).entry(winmm)), (TablePath::Unmeasured, None));
    for (path, usage) in [("first", 1), ("second", 2)] {
        assert_eq!(ledger.count("dwrite", Some(path.to_owned())), Ok(()));
        let dwrite = place(&mut ledger, "dwrite", 0x3000);
        assert_eq!((ledger.after(Deeds::NONE).path(dwrite), ledger.after(Deeds::NONE).entry(dwrite)), (TablePath::Known("first"), Some(Entry { path: "first", usage })));
    }
    let brought = place(&mut ledger, "rpcrt4", 0x4000);
    let stays = place(&mut ledger, "bcryptprimitives", 0x5000);
    assert_eq!(ledger.after(Deeds::NONE).entry(brought), Some(Entry { path: r"C:\Windows\System32\RPCRT4.dll", usage: 1 }));
    assert_eq!(ledger.after(Deeds::NONE).entry(stays), Some(Entry { path: r"C:\Windows\System32\bcryptPrimitives.dll", usage: STAYS }));
    assert_eq!((ledger.release("dwrite", Deeds::NONE), ledger.release("dwrite", Deeds::NONE)), (Ok(Released::Held), Ok(Released::Gone { left: None })));
    assert_eq!(ledger.after(Deeds::NONE).path(brought), TablePath::NotTable);
    assert_eq!(ledger.after(Deeds::NONE).path(Hinstance(0x9000)), TablePath::NotTable);
}
