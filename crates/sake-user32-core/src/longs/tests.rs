use proptest::prelude::*;

use super::{Halves, Reach, extra_exchanged, sign_extended};

proptest! {
    /// 二つの語は値の下と上の 32 ビットで、並べ直すと元の値。
    #[test]
    fn halves_join_back(value in any::<u64>()) {
        let halves = Halves::of(value);
        prop_assert_eq!(u64::from(halves.low), value & 0xFFFF_FFFF);
        prop_assert_eq!(u64::from(halves.high), value >> 32);
        prop_assert_eq!(halves.whole(), value);
    }

    /// 符号で伸ばした値は、LONG として読んだ数と同じ数。
    #[test]
    fn sign_extension_keeps_the_number(value in any::<u32>()) {
        prop_assert_eq!(sign_extended(value).cast_signed(), i64::from(value.cast_signed()));
    }

    /// 書き換えは、前の値を返し、幅の分のバイトだけを替える。外にかかれば何も変えない。
    #[test]
    fn extra_values_change_only_their_bytes(before in proptest::collection::vec(any::<u8>(), 0..24), offset in 0_u32..24, wide in any::<bool>(), value in any::<u64>()) {
        let reach = if wide { Reach::LongPtr } else { Reach::Long };
        let start = usize::try_from(offset).unwrap();
        let end = start.checked_add(reach.bytes()).unwrap();
        let mut after = before.clone();
        let old = extra_exchanged(&mut after, offset, reach, Some(value));
        match before.get(start..end) {
            None => {
                prop_assert_eq!(old, None);
                prop_assert_eq!(after, before);
            }
            Some(was) => {
                let mut expected = [0; 8];
                expected.iter_mut().zip(was).for_each(|(to, from)| *to = *from);
                prop_assert_eq!(old, Some(u64::from_le_bytes(expected)));
                prop_assert_eq!(after.get(..start), before.get(..start));
                prop_assert_eq!(after.get(end..), before.get(end..));
                let written = value.to_le_bytes();
                prop_assert_eq!(after.get(start..end), written.get(..reach.bytes()));
                let read = extra_exchanged(&mut after, offset, reach, None).map(u64::to_le_bytes);
                prop_assert_eq!(read.as_ref().and_then(|now| now.get(..reach.bytes())), written.get(..reach.bytes()));
            }
        }
    }
}
