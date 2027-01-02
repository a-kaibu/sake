//! 名前の分け方と、入れ物の覚え。

use kome::ThreadId;
use proptest::prelude::*;

use super::Blocks;
use super::host::{Naming, naming};

const HOST: &[u8] = b"SAKE";

proptest! {
    /// この機械の名前は大文字と小文字によらず、十進の四つの部品はその番地、空の部分のある名前は誰も答えない。
    #[test]
    fn names_are_sorted_by_their_shape(octets in any::<[u8; 4]>(), label in "[a-z][a-z-]{0,10}", upper in any::<bool>()) {
        let spelled = |text: &str| if upper { text.to_ascii_uppercase().into_bytes() } else { text.to_ascii_lowercase().into_bytes() };
        for own in ["sake", "localhost", "localhost."] {
            prop_assert_eq!(naming(&spelled(own), HOST), Naming::Own);
        }
        prop_assert_eq!(naming(b"", HOST), Naming::Own);
        let [a, b, c, d] = octets;
        prop_assert_eq!(naming(format!("{a}.{b}.{c}.{d}").as_bytes(), HOST), Naming::Literal(octets));
        prop_assert_eq!(naming(format!("{a}.{b}.{c}.0{d}").as_bytes(), HOST), Naming::Nobody);
        prop_assert_eq!(naming(format!("{a}.{b}.{c}.{d} ").as_bytes(), HOST), Naming::Nobody);
        prop_assert_eq!(naming(format!("{label}.invalid").as_bytes(), HOST), Naming::Elsewhere);
        prop_assert_eq!(naming(format!("{label}..invalid").as_bytes(), HOST), Naming::Nobody);
        prop_assert_eq!(naming(format!("{label} x").as_bytes(), HOST), Naming::Nobody);
    }

    /// 終わったスレッドの入れ物は、そのスレッドの分だけを一度返す。
    #[test]
    fn an_ended_thread_leaves_only_its_blocks(places in proptest::collection::vec(any::<u32>(), 3)) {
        let mut blocks = Blocks::default();
        let gone = ThreadId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1));
        let kept = ThreadId::saved(2, core::num::NonZeroU32::MIN, kome::InstanceId::new(1));
        for (slot, &place) in [super::Slot::Host, super::Slot::Service, super::Slot::Protocol].into_iter().zip(&places) {
            blocks.0.insert((gone, slot), place);
            blocks.0.insert((kept, slot), place);
        }
        prop_assert_eq!(blocks.left(gone), places);
        prop_assert!(blocks.left(gone).is_empty());
        prop_assert_eq!(blocks.left(kept).len(), 3);
    }
}
