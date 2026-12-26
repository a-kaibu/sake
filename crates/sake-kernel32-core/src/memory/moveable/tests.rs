use proptest::prelude::*;

use super::{Alloc, AllocRefused, Asked, Block, Family, Moveable, Resize, ResizeRefused};

fn families() -> impl Strategy<Value = Family> {
    prop_oneof![Just(Family::Global), Just(Family::Local)]
}

fn blocks() -> impl Strategy<Value = Moveable> {
    (proptest::option::of(any::<u32>()), any::<u32>(), prop_oneof![0u8..3, 253u8..=255, any::<u8>()], any::<bool>(), any::<bool>())
        .prop_map(|(data, size, locks, discardable, shared)| Moveable { data, size, locks, discardable, shared })
}

/// 意味のある旗を組み合わせた語と、任意の語。
fn words() -> impl Strategy<Value = u32> {
    let bit = |value: u32| prop_oneof![Just(0u32), Just(value)];
    prop_oneof![
        4 => (bit(2), bit(0x40), bit(0x80), prop_oneof![Just(0u32), Just(0x100), Just(0x200), Just(0xF00)], bit(0x2000)).prop_map(|(a, b, c, d, e)| a | b | c | d | e),
        1 => any::<u32>(),
    ]
}

/// 組の扱う旗の全て (MODIFY を含む)。
fn all(family: Family) -> u32 {
    match family {
        Family::Global => 0x21C2,
        Family::Local => 0x0FC2,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn allocation_reads_each_flag(family in families(), flags in words(), bytes in prop_oneof![0u32..3, any::<u32>()]) {
        let discardable = flags & family.discardable() != 0;
        let shared = flags & 0x2000 != 0 && family == Family::Global;
        let zeroed = flags & 0x40 != 0;
        let expected = if flags & !(all(family) & !0x80) != 0 {
            Err(AllocRefused::OtherFlags)
        } else if flags & 2 != 0 {
            Ok(Alloc::Moveable { zeroed, discardable, shared })
        } else if discardable || shared {
            Err(AllocRefused::FixedDiscardableOrShared)
        } else {
            Ok(Alloc::Fixed { size: if family == Family::Global && bytes == 0 { 1 } else { bytes }, zeroed })
        };
        prop_assert_eq!(family.alloc(Asked { flags, bytes }), expected);
    }

    #[test]
    fn reallocation_follows_the_block_and_the_flags(family in families(), block in blocks(), fixed: bool, flags in words(), bytes in prop_oneof![0u32..3, any::<u32>()]) {
        prop_assert_eq!(family.accepts_resize(flags), flags & !all(family) == 0);
        if !family.accepts_resize(flags) {
            return Ok(());
        }
        let (zeroed, movable, modify) = (flags & 0x40 != 0, flags & 2 != 0, flags & 0x80 != 0);
        let target = if fixed { Block::Fixed } else { Block::Moveable(block) };
        let expected = match (fixed, modify, bytes == 0) {
            (true, true, _) if movable => Err(ResizeRefused::ModifyFixedToMoveable),
            (true, true, _) => Ok(Resize::Keep),
            (true, false, true) => Err(ResizeRefused::FixedToZero),
            (true, false, false) => Ok(Resize::Fixed { zeroed, may_move: movable }),
            (false, true, _) => Ok(Resize::Mark(Moveable { discardable: flags & family.discardable() != 0, ..block })),
            (false, false, true) if !movable => Err(ResizeRefused::ZeroWithoutMoveable),
            (false, false, true) => Ok(if block.locks > 0 { Resize::Locked } else { Resize::Discard(block) }),
            (false, false, false) => Ok(Resize::Data { block, zeroed, may_move: movable || block.locks == 0 }),
        };
        prop_assert_eq!(family.resize(target, Asked { flags, bytes }), expected);
    }

    #[test]
    fn flags_report_what_the_block_is(family in families(), block in blocks()) {
        let entry = block.entry();
        prop_assert_eq!(entry & 0x3, 0x3);
        prop_assert_eq!(entry >> 16, u32::from(block.locks));
        prop_assert_eq!((entry & 0x4 != 0, entry & 0x8 != 0, entry & 0x8000 != 0), (block.discardable, block.data.is_none(), block.shared));
        prop_assert_eq!(entry & 0x7FF0, 0);
        let flags = block.flags(family);
        prop_assert_eq!(flags & 0xFF, u32::from(block.locks));
        prop_assert_eq!(flags & family.discardable() == family.discardable(), block.discardable);
        prop_assert_eq!(flags & 0x4000 != 0, block.data.is_none());
        prop_assert_eq!(flags & 0x2000 != 0, block.shared && family == Family::Global);
        prop_assert_eq!(flags & !(0x40FF | family.discardable() | 0x2000), 0);
    }

    #[test]
    fn locks_count_up_to_the_limit_and_back(block in blocks()) {
        match block.locked() {
            Some((locked, data)) => {
                prop_assert_eq!(Some(data), block.data);
                prop_assert_eq!(locked, Moveable { locks: if block.locks == 255 { 255 } else { block.locks.saturating_add(1) }, ..block });
                if block.locks < 255 {
                    prop_assert_eq!(locked.unlocked(), Some(block));
                }
            }
            None => prop_assert!(block.data.is_none()),
        }
        prop_assert_eq!(block.unlocked().map(|unlocked| unlocked.locks), block.locks.checked_sub(1));
    }
}
