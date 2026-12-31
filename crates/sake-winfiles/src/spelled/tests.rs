//! 単位の名前で調べる・作る・並べる処理の性質。Windows との照合は guest/treefind.c・guest/shmkdir.c の縦断試験。

use proptest::prelude::*;
use sake_host::ListedKind;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{attributes, create, list, read_long};
use crate::searching::sole::{SoleTree, path};

const DIRECTORY: u32 = 0x10;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    #[test]
    fn a_made_directory_is_seen_and_listed(parent in "d[a-z]{1,7}", child in "e[a-z]{1,7}", file in "f[a-z]{1,7}") {
        let mut tree = SoleTree::new(BTreeMap::new());
        let below = units(&format!("{parent}\\{child}"));
        prop_assert_eq!(create(&mut tree, &below).unwrap(), Err(WinError::PATH_NOT_FOUND));
        prop_assert_eq!(create(&mut tree, &units(&parent)).unwrap(), Ok(()));
        prop_assert_eq!(create(&mut tree, &below).unwrap(), Ok(()));
        prop_assert_eq!(create(&mut tree, &below).unwrap(), Err(WinError::ALREADY_EXISTS));
        prop_assert_eq!(attributes(&mut tree, &below).unwrap().map(|bits| bits & DIRECTORY), Ok(DIRECTORY));
        tree.place(&path(&[&parent, &file]));
        let seen = list(&mut tree, &units(&format!("{parent}\\"))).unwrap().unwrap();
        let kinds: Vec<(Vec<u16>, bool)> = seen.iter().map(|entry| (entry.name.to_units(), entry.kind == ListedKind::Directory)).collect();
        prop_assert_eq!(kinds, vec![(units(&child), true), (units(&file), false)]);
    }

    #[test]
    fn missing_and_unreachable_names_say_so(name in "d[a-z]{1,7}", long in 260_usize..300) {
        let mut tree = SoleTree::new(BTreeMap::new());
        prop_assert_eq!(attributes(&mut tree, &units(&name)).unwrap(), Err(WinError::FILE_NOT_FOUND));
        prop_assert_eq!(list(&mut tree, &units(&format!("{name}\\"))).unwrap(), Err(WinError::PATH_NOT_FOUND));
        for units in [units(&format!("D:\\{name}")), vec![0x61; long]] {
            prop_assert_eq!(attributes(&mut tree, &units).unwrap(), Err(WinError::PATH_NOT_FOUND));
            prop_assert_eq!(create(&mut tree, &units).unwrap(), Err(WinError::PATH_NOT_FOUND));
        }
    }

    #[test]
    fn a_name_longer_than_max_path_is_read_whole(length in 0_usize..600) {
        let name = vec![0x61_u8; length];
        let mut memory: BTreeMap<u32, u8> = (0x1000..).zip(name.iter().copied().chain([0])).collect();
        let mut tree = SoleTree::new(&mut memory);
        prop_assert_eq!(read_long(&mut tree, Va::new(0x1000)), Ok(vec![0x61_u16; length]));
        prop_assert!(matches!(read_long(&mut tree, Va::new(0x9000)), Err(Halt::Fault(_))));
    }
}
