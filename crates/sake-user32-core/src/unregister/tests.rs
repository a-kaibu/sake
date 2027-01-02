//! クラスを消す関数の性質。

use proptest::prelude::*;
use sake_winapi::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hinstance, Ansi};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::{SharedDcs, View, unregister_class};
use crate::classes::{Class, ClassExtra, ClassIcons, Usage};
use crate::testing::{guest_of, memory_at};

const AT: u32 = 0x0001_0000;
const OWNER: u32 = 0x0040_0000;

struct Shared(bool);

impl SharedDcs for Shared {
    fn shares(&self, _: u16) -> bool {
        self.0
    }
}

fn class(windows: Usage) -> Class {
    Class {
        encoding: Encoding::Ansi, key: b"ONE".to_vec().into_boxed_slice(), name: b"One".to_vec(), atom: 7, instance: OWNER, proc_addr: 0,
        style: 0, window_extra: 0, icons: ClassIcons::NONE, background: 0, cursor: 0, menu_name: None, windows,
    }
}

proptest! {
    /// 窓も分け合う DC も無いクラスだけが消える。
    #[test]
    fn only_an_unused_class_is_removed(alive: bool, shared: bool, known: bool, by_atom: bool) {
        let windows = if alive { Usage::default().created() } else { Usage::default() };
        let mut classes = BTreeMap::from([(7, class(windows))]);
        let mut extras = BTreeMap::from([(7, ClassExtra::zeroed(4))]);
        let mut memory = memory_at(AT, &[u32::from_le_bytes(*b"one\0")]);
        let view = View { classes: &mut classes, extras: &mut extras, dcs: &Shared(shared), guest: guest_of(&mut memory) };
        let asked = if by_atom { Va::new(if known { 7 } else { 8 }) } else { Va::new(AT) };
        let instance = Hinstance(if known || by_atom { OWNER } else { 1 });
        let found = unregister_class::<Ansi>(view, (asked, instance));
        let missing = if by_atom { WinError::INVALID_HANDLE } else { WinError::CLASS_DOES_NOT_EXIST };
        let expected = match (known, alive, shared) {
            (false, _, _) => Some(Answer::fail(missing, 0)),
            (true, true, _) => Some(Answer::fail(WinError::CLASS_HAS_WINDOWS, 0)),
            (true, false, true) => None,
            (true, false, false) => Some(Answer::new(1)),
        };
        prop_assert_eq!(found.ok(), expected);
        let removed = expected == Some(Answer::new(1));
        prop_assert_eq!((classes.is_empty(), extras.is_empty()), (removed, removed));
    }
}
