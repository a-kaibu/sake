//! Windows の文字列の読み出し。頁をまたぐ UTF-16 と、終端に続く見張りの頁。

#[cfg(test)]
#[path = "common/memory_kernel.rs"]
mod memory_kernel;

#[cfg(test)]
mod strings {
    use super::memory_kernel::{PAGE, kernel};
    use kome::{BackingOffset, GuestAddr, MapSource, Prot};
    use proptest::prelude::*;
    use sake_cpu::exec::{Access, Cause, MemFault};
    use sake_guestmem::region::{LinearRegion, Region, RegionSource, VecRegion};
    use sake_mem::guest::Va;
    use sake_mem::mem::{Backings, Memory};

    const SECOND: Va = Va::new(0x11000);

    fn with_pages<R>(region: &mut dyn Region, guard: bool, check: impl FnOnce(&mut Memory<'_>) -> R) -> R {
        let (mut kernel, process) = kernel();
        let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
        let length = PAGE.wrapping_mul(2);
        let backing = kernel.create_backing(process, length).unwrap();
        backings.insert(region, backing, length).unwrap();
        let source = MapSource::Backing { backing, offset: BackingOffset::new(0) };
        kernel.map(process, Va::new(0x10000).range(length).unwrap(), source, Prot::READ_WRITE).unwrap();
        if guard {
            backings.protect(&mut kernel, process, SECOND.range(PAGE).unwrap(), Prot::READ.guarded()).unwrap();
        }
        check(&mut Memory::new(&kernel, process, &mut backings, region))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        /// 単位の境が頁をまたぐ場合、片方だけが 0 の単位、対の無いサロゲートも含む。
        #[test]
        fn strings_stop_at_the_first_zero_or_the_unit_limit(
            start in 0x10ec0..=0x11000_u32,
            bytes in prop::collection::vec(1..=255_u8, 0..400),
            units in prop::collection::vec(prop_oneof![1..=u16::MAX, Just(0x100), Just(1), Just(0xd800)], 0..400),
            limit in prop_oneof![0..400_usize, Just(0), Just(usize::MAX)],
        ) {
            with_pages(&mut VecRegion::default(), false, |memory| {
                let at = Va::new(start);
                let data: Vec<_> = bytes.iter().copied().chain([0, 1]).collect();
                memory.write(at, &data).unwrap();
                prop_assert_eq!(memory.read_c_string(at, limit), Ok((bytes.len() < limit).then_some(bytes)));
                prop_assert_eq!(memory.read_c_string_into::<Vec<u8>>(at, limit), memory.read_c_string(at, limit));
                let data: Vec<_> = units.iter().copied().chain([0, 1]).flat_map(u16::to_le_bytes).collect();
                memory.write(at, &data).unwrap();
                prop_assert_eq!(memory.read_wide_string(at, limit), Ok((units.len() < limit).then_some(units)));
                prop_assert_eq!((memory.fault(), memory.broken()), (None, None));
                Ok(())
            })?;
        }
    }

    /// 終端が頁の最後にあれば次の頁には触れず、2 バイト目だけが見張りに掛かればその番地を知らせる。
    #[test]
    fn the_guard_is_reached_only_if_the_next_unit_needs_it() {
        let mut linear = LinearRegion::default();
        let mut store = sake_wasmi::Wasmi::new().unwrap().region();
        let regions: [&mut dyn Region; 2] = [&mut linear, &mut store];
        for region in regions {
            with_pages(region, true, |memory| {
                let at = Va::new(0x10efe);
                memory.write(at, &[1; 256]).unwrap();
                assert_eq!(memory.read_c_string(SECOND, 0), Ok(None));
                assert_eq!(memory.read_c_string(at, usize::MAX), Ok(Some(vec![1; 256])));
                assert_eq!(memory.read_wide_string(at, usize::MAX), Ok(Some(vec![0x101; 128])));
                assert_eq!(memory.read_wide_string(at.wrapping_add(1), 128), Ok(None));
                assert_eq!((memory.fault(), memory.guarded()), (None, None));
                let fault = MemFault { addr: SECOND.get(), access: Access::Read, cause: Cause::Guard };
                assert_eq!(memory.read_wide_string(at.wrapping_add(1), 129), Err(fault));
                assert_eq!(memory.guarded(), Some(GuestAddr::new(0x11000)));
                assert_eq!(memory.broken(), None);
            });
        }
    }
}
