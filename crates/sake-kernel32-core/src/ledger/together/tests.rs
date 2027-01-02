//! 一緒に読み込まれる DLL の表と golden の突き合わせ。

use super::{LOAD_SETS, TOGETHER, absent_after, brought, measured};
use crate::ledger::Ledger;
use crate::ledger::deeds::Deeds;
use crate::ledger::releasing::Released;

/// 一緒に読み込まれる DLL は元の DLL と同じ間だけ読み込まれ、残る DLL は放しても残る。
#[test]
fn companions_live_as_long_as_their_dll() {
    let present = |ledger: &Ledger, stem: &str| ledger.loaded(stem) || brought(ledger, stem).is_some();
    let mut ledger = Ledger::default();
    assert!(!present(&ledger, "rpcrt4") && !measured(&ledger, "rpcrt4") && measured(&ledger, "dwrite"));
    assert_eq!(ledger.count("dwrite", Some(String::from("path"))), Ok(()));
    assert!(present(&ledger, "rpcrt4") && measured(&ledger, "rpcrt4") && present(&ledger, "bcryptprimitives"));
    assert!(!present(&ledger, "user32") && brought(&ledger, "user32").is_none());
    assert_eq!(ledger.release("dwrite", Deeds::NONE), Ok(Released::Gone { left: None }));
    assert!(!present(&ledger, "rpcrt4") && present(&ledger, "bcryptprimitives") && measured(&ledger, "bcryptprimitives"));
}

proptest::proptest! {
    /// 組の一部でも組の全てで無い DLL は無いままで、組の外の DLL が一つでもあれば答えない。
    #[test]
    fn a_set_covers_its_subsets(keep in proptest::collection::vec(proptest::bool::ANY, LOAD_SETS[0].loads.len()), extra in proptest::bool::ANY) {
        let mut loaded: Vec<&str> = LOAD_SETS[0].loads.iter().zip(&keep).filter(|(_, keep)| **keep).map(|(name, _)| *name).collect();
        if extra {
            loaded.push("usp10");
        }
        proptest::prop_assert_eq!(absent_after(&loaded, "d2d1"), !extra);
        proptest::prop_assert!(!absent_after(&loaded, "user32"));
    }
}

/// 表は guest/dwmods.golden の行と同じ: 読み込んだ後に初めて読み込まれていた名前が一緒に読み込まれる DLL で、放した後も
/// 読み込まれていた名前が残る DLL。
#[test]
fn the_table_matches_the_golden() {
    const GOLDEN: &str = include_str!("../../../../../guest/dwmods.golden");
    let rows = |tag: &str| -> Vec<(&str, &str)> {
        let mut out = Vec::new();
        for line in GOLDEN.lines() {
            if let Some((name, path)) = line.strip_prefix(tag).and_then(|rest| rest.split_once(".dll=0x00000001 path=")) {
                out.push((name, path));
            }
        }
        out.sort_unstable();
        out
    };
    let before = rows("before ");
    for together in &TOGETHER {
        let mut loaded: Vec<(&str, &str)> = together.companions.iter().chain(together.stays).chain(&before).copied().collect();
        loaded.sort_unstable();
        let mut freed: Vec<(&str, &str)> = together.stays.iter().chain(&before).copied().collect();
        freed.sort_unstable();
        assert_eq!((rows("loaded "), rows("factory "), rows("released ")), (loaded.clone(), loaded.clone(), loaded));
        assert_eq!(rows("freed "), freed);
        let mut names: Vec<&str> = together.companions.iter().chain(together.stays).map(|&(name, _)| name).collect();
        names.sort_unstable();
        assert_eq!(crate::ledger::closures::closure(together.name), Some(names.as_slice()));
    }
}
