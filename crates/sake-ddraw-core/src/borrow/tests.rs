//! 表の引き当てと参照の数の性質。

use proptest::prelude::*;

use super::bench::{OUT, THIS, memory, run, table};
use super::*;
use crate::objects::{Object, Table};

/// クリッパ一つと、それを数え先にするテクスチャのインターフェイス (番地 0x41)。
fn faced(pending: bool) -> Table {
    let mut held = table(Kind::Clipper(Clipper { hwnd: None, owner: None, list: None, pending }));
    held.objects.insert(0x41, Object { refs: 1, kind: Kind::Texture { core: THIS.0 }, serial: 1 });
    held
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn ddraw_references_count_on_their_owner(count in any::<u32>(), pending in any::<bool>()) {
        let mut held = faced(pending);
        prop_assert_eq!(held.counted(0x41), THIS.0);
        prop_assert_eq!(held.counted(THIS.0), THIS.0);
        let lent = held.retain(ComObject(0x41), count);
        match count.checked_add(1) {
            Some(refs) => prop_assert_eq!(lent.unwrap(), refs),
            None => prop_assert!(lent.is_err()),
        }
        prop_assert_eq!(held.clipper_mut(THIS.0).is_ok(), !pending);
        prop_assert!(held.palette_mut(THIS.0).is_err());
        prop_assert!(held.kind_mut(THIS.0).is_ok());
        prop_assert!(held.kind_mut(0x42).is_err());
    }

    #[test]
    fn ddraw_words_come_back(words in any::<[u32; 4]>()) {
        let (mut held, mut memory) = (faced(false), memory());
        let back = run(&mut held, &mut memory, |mut s| {
            s.put_words(OUT, &words)?;
            s.words::<4>(OUT)
        });
        prop_assert_eq!(back.unwrap(), words);
    }
}
