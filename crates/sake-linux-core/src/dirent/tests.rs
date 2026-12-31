use proptest::prelude::*;

use super::*;
use crate::little::read;

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Device), Just(Kind::Directory), Just(Kind::File), Just(Kind::Link), Just(Kind::Fifo), Just(Kind::Socket)]
}

fn number() -> impl Strategy<Value = u64> {
    prop_oneof![0..100_u64, 0xffff_fffd..0x1_0000_0003_u64, any::<u64>()]
}

/// 全てを書けた並び。
fn whole(record: &Record) -> Vec<u8> {
    let (bytes, whole) = record.onto(&vec![0xAA; record.len()], record.len());
    assert!(whole);
    bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn records_can_be_read_back(
        number in number(),
        kind in kind(),
        place in any::<i64>(),
        next in any::<i64>(),
        first in any::<bool>(),
        name in proptest::collection::vec(1..=255u8, 1..256),
    ) {
        let entry = Entry { number, kind, place, name: &name };
        let narrow = u32::try_from(number).is_ok();
        let low = |value: i64| value.cast_unsigned() % (1 << 32);

        let wide = whole(&Record::new(&entry, next, first, Layout::Wide).unwrap());
        prop_assert_eq!(wide.len() % 8, 0);
        prop_assert!(wide.len() >= name.len().saturating_add(20) && wide.len() < name.len().saturating_add(28));
        prop_assert_eq!(read(&wide, 0, 8), number);
        prop_assert_eq!(read(&wide, 8, 8), next.cast_unsigned());
        prop_assert_eq!(read(&wide, 16, 2), length(&wide));
        prop_assert_eq!(wide[18], kind.value());
        prop_assert_eq!(&wide[19..19_usize.saturating_add(name.len())], &name[..]);
        prop_assert_eq!(wide[19_usize.saturating_add(name.len())], 0);

        let long = whole(&Record::new(&entry, next, first, Layout::Long).unwrap());
        prop_assert_eq!(long.len() % 8, 0);
        prop_assert!(long.len() >= name.len().saturating_add(20) && long.len() < name.len().saturating_add(28));
        prop_assert_eq!(read(&long, 0, 8), number);
        prop_assert_eq!(read(&long, 8, 8), next.cast_unsigned());
        prop_assert_eq!(read(&long, 16, 2), length(&long));
        prop_assert_eq!(&long[18..18_usize.saturating_add(name.len())], &name[..]);
        prop_assert_eq!(long[18_usize.saturating_add(name.len())], 0);
        prop_assert_eq!(long.last(), Some(&kind.value()));

        match Record::new(&entry, next, first, Layout::Narrow) {
            Ok(record) => {
                prop_assert!(narrow);
                let bytes = whole(&record);
                prop_assert_eq!(bytes.len() % 4, 0);
                prop_assert_eq!(read(&bytes, 0, 4), number);
                prop_assert_eq!(read(&bytes, 4, 4), low(next));
                prop_assert_eq!(read(&bytes, 8, 2), length(&bytes));
                prop_assert_eq!(&bytes[10..10_usize.saturating_add(name.len())], &name[..]);
                prop_assert_eq!(bytes[10_usize.saturating_add(name.len())], 0);
                prop_assert_eq!(bytes.last(), Some(&kind.value()));
            }
            Err(errno) => {
                prop_assert!(!narrow);
                prop_assert_eq!(errno, Errno::Overflow);
            }
        }

        match Record::single(&entry) {
            Ok(record) => {
                let bytes = whole(&record);
                prop_assert_eq!(bytes.len(), name.len().saturating_add(11));
                prop_assert_eq!(read(&bytes, 0, 4), number);
                prop_assert_eq!(read(&bytes, 4, 4), low(place));
                prop_assert_eq!(read(&bytes, 8, 2), u64::try_from(name.len()).unwrap());
                prop_assert_eq!(&bytes[10..10_usize.saturating_add(name.len())], &name[..]);
            }
            Err(errno) => {
                prop_assert!(!narrow);
                prop_assert_eq!(errno, Errno::Overflow);
            }
        }
    }

    /// 書ける長さが足りなければ、その長さを越えず、書けなかったと答える。
    #[test]
    fn little_room_is_never_overrun(name in proptest::collection::vec(1..=255u8, 1..64), first in any::<bool>(), room in 0..100_usize, wide in any::<bool>()) {
        let entry = Entry { number: 1, kind: Kind::File, place: 0, name: &name };
        let layout = if wide { Layout::Wide } else { Layout::Narrow };
        let record = Record::new(&entry, 1, first, layout).unwrap();
        let (bytes, all) = record.onto(&vec![0; record.len()], room);
        prop_assert_eq!(bytes.len(), room.min(record.len()));
        // (後ろの詰め物は欄でないので、全ての欄は並びより短い所で書き終わることがある)
        prop_assert!(!all || room >= 10_usize.saturating_add(name.len()));
    }
}

/// 並びの長さの欄の値。
fn length(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap()
}
