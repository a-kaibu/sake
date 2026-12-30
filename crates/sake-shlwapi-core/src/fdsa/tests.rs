//! 要素を入れる・消すときの写しの性質。

use proptest::prelude::*;

use super::{Array, Shift, narrowed};

proptest! {
    /// 写しをバイトの列に施すと、入れる番号に一つ分の隙間が開き、消す番号の要素だけが無くなる。隙間を開けて詰めれば元に戻る。
    #[test]
    fn shifts_move_one_item(size in 1u8..9, items in prop::collection::vec(any::<u64>(), 0..12), at in 0usize..14) {
        let width = usize::from(size);
        let item = |value: &u64| value.to_le_bytes().get(..width).map(<[u8]>::to_vec).expect("8 バイトまで");
        let bytes: Vec<u8> = items.iter().flat_map(item).collect();
        let base = 0x1000u32;
        let count = i32::try_from(items.len()).expect("小さい数");
        let index = i32::try_from(at).expect("小さい番号");
        let array = Array { count, items: base, capacity: count.saturating_add(1), grow: 1, size, flags: 0, rest: 0 };
        let moved = |shift: Shift, bytes: &[u8]| {
            let place = |at: u32| usize::try_from(at.saturating_sub(base)).expect("小さい位置");
            let len = usize::try_from(shift.len).expect("小さい長さ");
            let mut bytes = bytes.to_vec();
            bytes.resize(items.len().saturating_add(1).saturating_mul(width), 0);
            bytes.copy_within(place(shift.from)..place(shift.from).saturating_add(len), place(shift.to));
            bytes
        };
        match array.opening(index) {
            None => prop_assert!(at > items.len()),
            Some(shift) => {
                prop_assert!(at <= items.len());
                let opened = moved(shift, &bytes);
                let mut expected = items.clone();
                expected.insert(at, 0);
                for (place, value) in expected.iter().enumerate().filter(|(place, _)| *place != at) {
                    prop_assert_eq!(opened.chunks(width).nth(place).map(<[u8]>::to_vec), Some(item(value)));
                }
                let grown = Array { count: count.saturating_add(1), ..array };
                let closed = grown.closing(index).map(|shift| moved(shift, &opened));
                prop_assert_eq!(closed.as_ref().and_then(|closed| closed.get(..bytes.len())), Some(bytes.as_slice()));
            }
        }
        prop_assert_eq!(array.closing(index).is_some(), at < items.len());
    }

    /// 64 ビットの形に書いて読み戻すと、詰め物が何であっても元の 16 バイトになる。
    #[test]
    fn the_wide_layout_keeps_every_field(bytes in any::<[u8; 16]>(), padding in any::<[u8; 4]>()) {
        let fields = Array::from_bytes(bytes).wide_fields();
        let mut wide = [0u8; 24];
        for (to, from) in wide.iter_mut().zip(fields.count.iter().chain(&padding).chain(&fields.rest)) {
            *to = *from;
        }
        prop_assert_eq!(narrowed(wide), Some(bytes));
    }
}
