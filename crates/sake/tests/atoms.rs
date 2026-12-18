//! 縦断シナリオ: アトムとウィンドウのプロパティ (`guest/atoms.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/atoms.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod atoms {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{ATOMS, ATOMS_EXIT, ATOMS_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(ATOMS, ATOMS_GOLDEN, ATOMS_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }

    proptest! {
        /// 消した番号は、後に消したものから先に使い直す (Windows 実機: guest/atoms.c の reuse)。足すたびの番号は
        /// 生きている番号と重ならず、全て 0xC000 以上。
        #[test]
        fn freed_numbers_come_back_last_in_first_out(count in 1usize..12, deleted in proptest::collection::vec(any::<prop::sample::Index>(), 0..12)) {
            let mut atoms = sake::win::kernel32::atoms::Atoms::default();
            let mut live = Vec::new();
            for number in 0..count {
                let atom = atoms.add(format!("Name{number}").as_bytes());
                prop_assert!(atom.is_some_and(|atom| atom >= sake::win::kernel32::atoms::FIRST_STRING_ATOM && !live.contains(&atom)));
                live.extend(atom);
            }
            let mut freed = Vec::new();
            for index in deleted {
                if live.is_empty() {
                    break;
                }
                let atom = live.remove(index.index(live.len()));
                prop_assert!(atoms.delete(atom));
                prop_assert!(!atoms.delete(atom));
                freed.push(atom);
            }
            for (number, expected) in freed.iter().rev().enumerate() {
                prop_assert_eq!(atoms.add(format!("Fresh{number}").as_bytes()), Some(*expected));
            }
        }
    }
}
