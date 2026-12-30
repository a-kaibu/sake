//! 名前と番号の表の形。機械語の働きは、sake-mac の実行の試験で確かめる。

use proptest::prelude::*;

use super::numbers::CALLS;
use super::numbers::every;
use super::{CLASS, Call, Named, library};
use crate::libsystem::PAGE;

#[test]
fn numbers_read_back() {
    for call in CALLS {
        assert_eq!(Call::from_number(call.number()), Some(call));
    }
    assert_eq!(Call::from_number(CLASS | 0xFF), None);
    assert_eq!(Call::from_number(0x7F00_0000), None);
}

#[test]
fn every_name_has_its_place() {
    let base = 0x10_0000;
    let library = library(base);
    let page = u64::try_from(PAGE).unwrap();
    assert!(library.code.len() <= PAGE && library.data.len() <= PAGE);
    for (name, at) in &library.symbols {
        assert_eq!(library.find(name), Some(*at));
        assert!((base..base + 2 * page).contains(at));
    }
    for (_, at) in library.methods.iter().chain(&library.class_methods) {
        assert!((base..base + page).contains(at) && at % 16 == 0);
    }
    for (named, at) in &library.selectors {
        let from = usize::try_from(at - base - page).unwrap();
        assert!(library.data[from..].starts_with(named.name()));
    }
    assert_eq!(library.selectors.len(), Named::ALL.len());
    assert_eq!(library.find(b"_objc_msgSend_stret"), None);
}

proptest! {
    /// 番号は全ての呼び出しの順で、その外の番号も、別の組の番号も、何も指さない。
    #[test]
    fn a_number_names_one_call(offset in prop_oneof![0..64_u32, any::<u32>()]) {
        let listed = usize::try_from(offset).ok().and_then(|at| every().nth(at));
        prop_assert_eq!(Call::from_number(CLASS.wrapping_add(offset)), listed);
    }
}
