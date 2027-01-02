use proptest::prelude::*;

use crate::errno::Errno;
use crate::uring::{Backing, ELEMENT_BYTES, Framing, Received, Rooms, Fate, Groups, Mapped, Mapping, Offered, Place, Pool, Provision, RingAsking, Wish, admits_ring, asked_group, asked_status};

proptest! {
    #[test]
    fn ring_groups_follow_the_head(
        group in prop_oneof![0_u16..3, Just(900_u16)],
        order in 0_u32..4,
        used in 0_u16..12,
        tail in any::<u16>(),
        element in any::<[u8; 16]>(),
        listed in 0_u32..2,
    ) {
        let entries = 1_u16 << order;
        let mut groups = Groups::default();
        prop_assert_eq!(groups.head(group), Err(Errno::NoEntry));
        prop_assert_eq!(groups.unmap(group), Err(Errno::NoEntry));
        prop_assert_eq!(groups.provide(Provision { group, address: 0x1000, length: 8, count: listed, first: 0 }), Ok(()));
        if listed > 0 {
            prop_assert_eq!(groups.registrable(group), Err(Errno::Exists));
            prop_assert_eq!((groups.head(group), groups.unmap(group)), (Err(Errno::Invalid), Err(Errno::Invalid)));
            return Ok(());
        }
        prop_assert_eq!(groups.registrable(group), Ok(()));
        groups.map(RingAsking { backing: Backing::Given(0x2000), entries, group });
        prop_assert_eq!(groups.registrable(group), Err(Errno::Exists));
        prop_assert_eq!(groups.provide(Provision { group, address: 0x1000, length: 8, count: 1, first: 0 }), Err(Errno::Invalid));
        prop_assert_eq!(groups.remove(group, 1), Err(Errno::Invalid));
        prop_assert_eq!(groups.take(group), None);
        let buffer = Offered::read(&element);
        prop_assert_eq!(&buffer.address.to_le_bytes(), &element[..8]);
        prop_assert_eq!(&buffer.length.to_le_bytes(), &element[8..12]);
        prop_assert_eq!(&buffer.id.to_le_bytes(), &element[12..14]);
        for _ in 0..used {
            groups.settle(group, buffer, Fate::Returned);
            groups.settle(group, buffer, Fate::Used);
        }
        prop_assert_eq!(groups.head(group), Ok(used));
        let mapping = groups.mapping(group).unwrap();
        prop_assert_eq!(mapping, Mapping { head: used, mask: entries.wrapping_sub(1) });
        let place = u32::from(used.checked_rem(entries).unwrap()).wrapping_mul(ELEMENT_BYTES);
        prop_assert_eq!(mapping.next(tail), (tail != used).then_some(place));
        prop_assert_eq!(groups.unmap(group), Ok(()));
        prop_assert_eq!(groups.mapping(group), None);
        prop_assert_eq!(groups.head(group), Err(if group < 64 { Errno::Invalid } else { Errno::NoEntry }));
        // (小さい番号の組は作り直しても先頭が続き、他は始めから)
        prop_assert_eq!(groups.registrable(group), Ok(()));
        groups.map(RingAsking { backing: Backing::Kernel, entries, group });
        prop_assert_eq!(groups.head(group), Ok(if group < 64 { used } else { 0 }));
    }

    #[test]
    fn pool_slots_are_reused_best_fit(wishes in proptest::collection::vec((0_u16..5, 1_u32..5, any::<bool>()), 0..40)) {
        // (組ごとの (番号, 大きさ) と、空いた (番号, 大きさ) を別に数えるモデル)
        let mut used: Vec<(u16, u32, u32)> = Vec::new();
        let mut free: Vec<(u32, u32)> = Vec::new();
        let mut made = 0_u32;
        let mut pool = Pool::default();
        for (group, pages, release) in wishes {
            if let Some(at) = used.iter().position(|held| held.0 == group) {
                if release {
                    let (_, slot, bytes) = used.remove(at);
                    free.push((slot, bytes));
                    pool.release(group);
                }
            } else {
                let bytes = pages.checked_mul(3000).unwrap();
                let fit = free.iter().copied().filter(|held| held.1 >= bytes).min_by_key(|held| (held.1, held.0));
                let (slot, size) = fit.unwrap_or((made, bytes));
                if fit.is_none() {
                    made = made.checked_add(1).unwrap();
                }
                free.retain(|held| held.0 != slot);
                used.push((group, slot, size));
                prop_assert_eq!(pool.take(Wish { group, bytes }), Place { slot, bytes: size });
                prop_assert_eq!(Place { slot, bytes: size }.part(), slot.checked_add(2).unwrap());
                let mappable = Place { slot, bytes: size }.mappable();
                prop_assert!(mappable.is_power_of_two() && mappable >= u64::from(size) && mappable.is_multiple_of(4096) && (mappable == 4096 || mappable / 2 < u64::from(size)));
            }
            prop_assert_eq!(pool.find(group), used.iter().find(|held| held.0 == group).map(|held| Place { slot: held.1, bytes: held.2 }));
            for span in [4096_u64, 8192, 16384] {
                let held = used.iter().find(|held| held.0 == group).map(|held| Place { slot: held.1, bytes: held.2 });
                let fits = held.filter(|place| span <= u64::from(place.bytes.div_ceil(4096).next_power_of_two()).checked_mul(4096).unwrap());
                prop_assert_eq!(pool.mapped(Mapped { group, span }), fits.ok_or(Errno::Invalid));
            }
            prop_assert_eq!(pool.parts().collect::<Vec<u32>>(), (2..made.checked_add(2).unwrap()).collect::<Vec<u32>>());
        }
    }

    #[test]
    fn ring_registrations_are_checked_as_linux_does(
        address in prop_oneof![Just(0_u64), Just(0x2000), Just(0x2001)],
        entries in prop_oneof![0_u32..10, Just(32768), Just(65536), any::<u32>()],
        group in prop_oneof![any::<u16>()],
        flags in 0_u16..4,
        reserved in 0_u8..2,
    ) {
        let mut bytes = [0; 40];
        bytes[..8].copy_from_slice(&address.to_le_bytes());
        bytes[8..12].copy_from_slice(&entries.to_le_bytes());
        bytes[12..14].copy_from_slice(&group.to_le_bytes());
        bytes[14..16].copy_from_slice(&flags.to_le_bytes());
        bytes[39] = reserved;
        let invalid = Err(Errno::Invalid);
        let mapped = flags == 1;
        let expected = if reserved != 0 || flags > 1 || (!mapped && address == 0x2001) || (mapped && address != 0) {
            invalid
        } else if !mapped && address == 0 {
            Err(Errno::BadAddress)
        } else if !entries.is_power_of_two() || entries >= 65536 {
            invalid
        } else {
            let backing = if mapped { Backing::Kernel } else { Backing::Given(address) };
            Ok(RingAsking { backing, entries: u16::try_from(entries).unwrap(), group })
        };
        prop_assert_eq!(admits_ring(&bytes), expected);
        prop_assert_eq!(asked_group(&bytes), if reserved != 0 || flags != 0 { Err(Errno::Invalid) } else { Ok(group) });
        let mut status = [0; 40];
        status[..4].copy_from_slice(&entries.to_le_bytes());
        status[39] = reserved;
        let asked = match u16::try_from(entries) {
            _ if reserved != 0 => Err(Errno::Invalid),
            Ok(group) => Ok(group),
            Err(_) => Err(Errno::NoEntry),
        };
        prop_assert_eq!(asked_status(&status), asked);
    }

    #[test]
    fn framed_messages_are_laid_out_as_linux_does(
        name in prop_oneof![0_u32..300, Just(0x7FFF_FFF0), any::<u32>()],
        control in prop_oneof![0_u64..100, Just(0x7FFF_FFF0), Just(0x1_0000_0008), any::<u64>()],
        length in prop_oneof![0_u32..400, any::<u32>()],
        fields in any::<[u32; 4]>(),
    ) {
        // (`int` の足し算を 64 ビットで数え直す)
        let low = i64::from(u32::try_from(control & 0xFFFF_FFFF).unwrap().cast_signed());
        let first = i64::from(name.cast_signed()).checked_add(16).unwrap();
        let sum = first.checked_add(low).unwrap();
        // (二回の足し算のそれぞれで桁あふれを見る)
        let over = name.cast_signed() < 0 || first > i64::from(i32::MAX) || sum > i64::from(i32::MAX) || sum < i64::from(i32::MIN);
        let framing = Framing::new(Rooms { name, control });
        prop_assert_eq!(framing.map(|framing| (framing.name(), framing.control())), if over { Err(Errno::Overflow) } else { Ok((name, control)) });
        if let Ok(framing) = framing {
            let before = u128::from(control).checked_add(name.into()).unwrap().checked_add(16).unwrap();
            prop_assert_eq!(u128::from(framing.before_payload()), before.min(u64::MAX.into()));
            let room = u128::from(length).checked_sub(before).map(|room| u32::try_from(room).unwrap());
            prop_assert_eq!(framing.payload(length), room.ok_or(Errno::BadAddress));
        }
        let [a, b, c, d] = fields;
        let header = Received { name: a, control: b, payload: c, flags: d }.header();
        let read: Vec<u32> = header.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        prop_assert_eq!(read, fields.to_vec());
    }
}
