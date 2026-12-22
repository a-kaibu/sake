//! USER の値 (`win::user32`) の性質: MSG と RECT のバイトの形は往復し、幅と高さは負にならない。
//! MSG の時刻は GetTickCount の時計の格子で進む。アトムは 0xC000 から、ウィンドウのハンドルは 0x0001_0002 から
//! 2 ずつ、尽きるまで二度と同じ値を返さない。クラスの名前は ASCII の大文字で比べる。

#[cfg(test)]
mod user_values {
    use std::collections::BTreeSet;

    use kome::Instant;
    use proptest::prelude::*;
    use sake::win::user32::{Message, Point, Rect, TickCount, User, class_key};

    proptest! {
        #[test]
        fn messages_round_trip_their_bytes(words in any::<[u32; 5]>(), x in any::<i32>(), y in any::<i32>()) {
            let [hwnd, message, wparam, lparam, time] = words;
            let value = Message { hwnd, message, wparam, lparam, time: TickCount::from_guest(time), pt: Point { x, y } };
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
            prop_assert_eq!(rect.is_empty(), width == 0 || height == 0);
        }

        /// MSG の時刻は GetTickCount の時計: 1 ミリ秒の時計より先へ 1 ミリ秒を超えて進まず、16 ミリ秒を超えて遅れない。
        /// 進むときは 15 か 16 ずつ (時計の割り込みの格子)。
        #[test]
        fn tick_counts_never_run_ahead_and_step_with_the_clock(nanos in 0u64..(1 << 62), step in 1u64..40_000_000) {
            let tick = TickCount::at(Instant::from_nanos(nanos)).get();
            let millis = u32::try_from((nanos / 1_000_000) % (1 << 32)).unwrap();
            let ahead = tick.wrapping_sub(millis).cast_signed();
            prop_assert!((-16..=1).contains(&ahead), "1 ミリ秒の時計との差 {}", ahead);
            let later = TickCount::at(Instant::from_nanos(nanos.wrapping_add(step))).get();
            let moved = later.wrapping_sub(tick);
            prop_assert!(moved == 0 || (15..=16).contains(&moved) || step > 15_625_000, "進んだ量 {}", moved);
        }

        #[test]
        fn class_names_compare_in_ascii_upper_case(name in prop::collection::vec(any::<u8>(), 0..16)) {
            let key = class_key(name.clone());
            prop_assert_eq!(class_key(key.clone()), key.clone(), "冪等");
            prop_assert_eq!(class_key(name.to_ascii_lowercase()), key);
        }
    }

    #[test]
    fn atoms_and_handles_are_fresh_until_they_run_out() {
        let mut user = User::new(sake::run::Screen::Xga);
        let atoms: Vec<u16> = std::iter::from_fn(|| user.take_atom()).collect();
        assert_eq!(atoms.first(), Some(&0xC000));
        assert_eq!(atoms.len(), usize::from(u16::MAX.wrapping_sub(0xC000)), "0xFFFE の次は無い (0xFFFF は返さない)");
        assert_eq!(atoms.iter().collect::<BTreeSet<_>>().len(), atoms.len());
        assert_eq!(user.take_atom(), None, "尽きた後も無い");
        let hwnds: Vec<u32> = (0..1000).map_while(|_| user.take_hwnd()).map(|hwnd| hwnd.0).collect();
        assert_eq!(hwnds.first(), Some(&0x0001_0002));
        // デスクトップのハンドル (0x0001000C) は飛ばし、他は 2 ずつ増える。
        assert!(!hwnds.contains(&0x0001_000C));
        assert!(hwnds.windows(2).all(|pair| match (pair.first().copied(), pair.get(1).copied()) {
            (Some(0x0001_000A), Some(next)) => next == 0x0001_000E,
            (Some(first), Some(next)) => next == first.wrapping_add(2),
            _ => false,
        }));
    }
}
