//! 固定した内容と、対応の移し替え。

#[cfg(test)]
mod pinned {
    use kome::{Access, AddrWidth, InstanceId, Kernel, Limits, Prot};
    use proptest::prelude::*;
    use sake_guestmem::region::VecRegion;
    use sake_process::space::Spaces;

    const PAGE: u64 = 4096;
    const BASE: u64 = 0x10_0000;

    fn read_write() -> Prot {
        Prot::NONE.with_if(Access::Read, true).with_if(Access::Write, true)
    }

    fn at(page: u64) -> u64 {
        BASE.saturating_add(page.saturating_mul(PAGE))
    }

    proptest! {
        #[test]
        fn a_pinned_page_outlives_its_address(first in 0_u64..6, count in 1_u64..6, byte in 1_u8..255) {
            let kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
            let (mut spaces, process) = Spaces::alone(kernel, VecRegion::default(), AddrWidth::Bits32).unwrap();
            let mut space = spaces.of(process);
            space.place(&(at(0)..at(3)), read_write(), &[]).unwrap().unwrap();
            space.place(&(at(3)..at(12)), read_write(), &[]).unwrap().unwrap();
            let range = at(first)..at(first.saturating_add(count));
            prop_assert!(space.write(range.start, &[byte]).unwrap());
            let pinned = space.pin(&range).unwrap();
            prop_assert_eq!(pinned.length(), count.saturating_mul(PAGE));
            space.unmap(&(at(0)..at(12))).unwrap().unwrap();
            let shown = space.show_pinned(&pinned, &(BASE..BASE.saturating_add(PAGE.saturating_mul(100)))).unwrap().unwrap();
            let mut seen = [0];
            prop_assert!(space.read(shown.start, &mut seen).unwrap());
            prop_assert_eq!(seen, [byte]);
            prop_assert!(space.write(shown.start.saturating_add(count.saturating_mul(PAGE)).saturating_sub(1), &[byte]).unwrap());
            space.unmap(&shown).unwrap().unwrap();
            spaces.unpin(pinned).unwrap();
            spaces.of(process).finish().unwrap();
        }

        #[test]
        fn moved_pages_keep_their_contents(byte in 1_u8..255, skip in 0_u64..3) {
            let kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
            let (mut spaces, process) = Spaces::alone(kernel, VecRegion::default(), AddrWidth::Bits32).unwrap();
            let mut space = spaces.of(process);
            space.place(&(at(0)..at(4)), read_write(), &[]).unwrap().unwrap();
            prop_assert!(space.write(at(skip).saturating_add(5), &[byte]).unwrap());
            let pinned = space.pin(&(at(skip)..at(skip.saturating_add(1)))).unwrap();
            space.alias(&(at(0)..at(4)), at(20), read_write()).unwrap();
            space.unmap(&(at(0)..at(4))).unwrap().unwrap();
            let mut seen = [0];
            prop_assert!(space.read(at(skip.saturating_add(20)).saturating_add(5), &mut seen).unwrap());
            prop_assert_eq!(seen, [byte]);
            prop_assert!(space.write(at(skip.saturating_add(20)).saturating_add(5), &[byte ^ 1]).unwrap());
            let shown = space.show_pinned(&pinned, &(BASE..BASE.saturating_add(PAGE.saturating_mul(100)))).unwrap().unwrap();
            prop_assert!(space.read(shown.start.saturating_add(5), &mut seen).unwrap());
            prop_assert_eq!(seen, [byte ^ 1]);
            space.unmap(&shown).unwrap().unwrap();
            spaces.unpin(pinned).unwrap();
            spaces.of(process).finish().unwrap();
        }
    }
}
