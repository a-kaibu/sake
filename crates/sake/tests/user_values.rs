//! USER の値 (`win::user32`) の性質: MSG と RECT のバイトの形は往復し、幅と高さは負にならない。
//! 時刻のミリ秒は 32 ビットで回る。アトムは 0xC000 から、ウィンドウのハンドルは 0x0001_0002 から
//! 2 ずつ、尽きるまで二度と同じ値を返さない。クラスの名前は ASCII の大文字で比べる。

#[cfg(test)]
mod user_values {
    use std::collections::BTreeSet;

    use kome::Instant;
    use proptest::prelude::*;
    use sake::win::user32::{Message, Point, Rect, User, class_key, millis};

    proptest! {
        #[test]
        fn messages_round_trip_their_bytes(words in any::<[u32; 5]>(), x in any::<i32>(), y in any::<i32>()) {
            let [hwnd, message, wparam, lparam, time] = words;
            let value = Message { hwnd, message, wparam, lparam, time, pt: Point { x, y } };
            let bytes = value.to_bytes();
            prop_assert_eq!(Message::from_bytes(&bytes), value);
            prop_assert_eq!(bytes.get(0..4).map(<[u8]>::to_vec), Some(hwnd.to_le_bytes().to_vec()), "先頭は hwnd");
            prop_assert_eq!(bytes.get(24..28).map(<[u8]>::to_vec), Some(y.to_le_bytes().to_vec()), "最後は pt.y");
        }

        #[test]
        fn rectangles_round_trip_and_never_have_a_negative_size(left in any::<i32>(), top in any::<i32>(), right in any::<i32>(), bottom in any::<i32>()) {
            let rect = Rect { left, top, right, bottom };
            prop_assert_eq!(Rect::from_bytes(rect.bytes()), rect);
            let (width, height) = rect.size();
            prop_assert_eq!(i64::from(width), i64::from(right).wrapping_sub(i64::from(left)).max(0).min(i64::from(u32::MAX)));
            prop_assert_eq!(i64::from(height), i64::from(bottom).wrapping_sub(i64::from(top)).max(0).min(i64::from(u32::MAX)));
        }

        #[test]
        fn milliseconds_wrap_at_32_bits(nanos in any::<u64>()) {
            let expected = (nanos / 1_000_000) % (1u64 << 32);
            prop_assert_eq!(u64::from(millis(Instant::from_nanos(nanos))), expected);
        }

        #[test]
        fn class_names_compare_in_ascii_upper_case(name in prop::collection::vec(any::<u8>(), 0..16)) {
            let key = class_key(&name);
            prop_assert_eq!(class_key(&key), key.clone(), "冪等");
            prop_assert_eq!(class_key(&name.to_ascii_lowercase()), key);
        }
    }

    #[test]
    fn atoms_and_handles_are_fresh_until_they_run_out() {
        let mut user = User::default();
        let atoms: Vec<u16> = std::iter::from_fn(|| user.take_atom()).collect();
        assert_eq!(atoms.first(), Some(&0xC000));
        assert_eq!(atoms.len(), usize::from(u16::MAX.wrapping_sub(0xC000)), "0xFFFE の次は無い (0xFFFF は返さない)");
        assert_eq!(atoms.iter().collect::<BTreeSet<_>>().len(), atoms.len());
        assert_eq!(user.take_atom(), None, "尽きた後も無い");
        let hwnds: Vec<u32> = (0..1000).map_while(|_| user.take_hwnd()).map(|hwnd| hwnd.0).collect();
        assert_eq!(hwnds.first(), Some(&0x0001_0002));
        assert!(hwnds.windows(2).all(|pair| pair.get(1).copied() == pair.first().map(|first| first.wrapping_add(2))));
    }
}
