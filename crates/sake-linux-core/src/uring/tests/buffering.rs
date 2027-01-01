//! 登録するバッファの確かめの性質。

use proptest::prelude::*;

use crate::errno::Errno;
use crate::uring::{Vector, Wanted, admits_buffers};

proptest! {
    #[test]
    fn a_buffer_covers_its_own_pages(base in 1_u64..1 << 40, length in 1_u64..1 << 31, skip in 0_u64..1 << 31, asked in 0_u64..1 << 32, count in 0_u32..40_000) {
        prop_assert_eq!(admits_buffers(count).is_ok(), (1..=16384).contains(&count));
        let region = Vector { base, length }.region();
        if length > 1 << 30 {
            prop_assert_eq!(region, Err(Errno::BadAddress));
            return Ok(());
        }
        let region = region.unwrap().unwrap();
        let pages = region.pages();
        prop_assert!(pages.start <= base && base.saturating_sub(pages.start) < 4096);
        prop_assert!(pages.end >= base.saturating_add(length) && pages.end.saturating_sub(base.saturating_add(length)) < 4096);
        let wanted = Wanted { address: base.saturating_add(skip), length: asked };
        match region.within(wanted) {
            Ok(offset) => {
                prop_assert!(skip.saturating_add(asked) <= length);
                prop_assert_eq!(pages.start.saturating_add(offset), base.saturating_add(skip));
            }
            Err(refused) => {
                prop_assert_eq!(refused, Errno::BadAddress);
                prop_assert!(skip.saturating_add(asked) > length);
            }
        }
        prop_assert_eq!(region.within(Wanted { address: base.saturating_sub(1), length: 0 }), Err(Errno::BadAddress));
        prop_assert_eq!(Vector { base: 0, length: 0 }.region(), Ok(None));
        prop_assert_eq!(Vector { base: 0, length }.region(), Err(Errno::BadAddress));
        prop_assert_eq!(Vector { base, length: 0 }.region(), Err(Errno::BadAddress));
        prop_assert_eq!(Vector { base: u64::MAX, length: 1 }.region(), Err(Errno::Overflow));
    }
}
