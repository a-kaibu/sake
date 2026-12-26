//! 流れの位置の計算の性質。

use proptest::prelude::*;

use super::{Cursor, Origin, Part, Stretch, advanced, skipped, within};

/// 任意の起点。
fn origin() -> impl Strategy<Value = Origin> {
    prop_oneof![Just(Origin::Start), Just(Origin::Here), Just(Origin::End)]
}

proptest! {
    /// 起点の語は元に戻り、3 以上の語は起点でない。
    #[test]
    fn origins_have_their_words(word: u32) {
        prop_assert_eq!(Origin::of(word).is_ok(), word < 3);
        if let Ok(found) = Origin::of(word) {
            prop_assert_eq!(found.word(), word);
        }
    }

    /// 動いた先はメモリの流れでは大きさ以下、一部の流れでは在る分以下。
    #[test]
    fn seeking_stays_inside(origin in origin(), by: i64, at: u32, size: u32, present: u32) {
        if let Ok(to) = (Cursor { at, size }).sought(origin, by) {
            prop_assert!(to <= size);
        }
        let part = Part { at: at.into(), size: size.into(), present: present.min(size).into() };
        if origin == Origin::Start {
            prop_assert_eq!(part.reached(origin, by), u64::try_from(by).ok());
        }
        if let Ok(to) = part.sought(origin, by) {
            prop_assert!(to <= part.present);
        }
    }

    /// 進んだ分と残りは合わせて大きさになり、番地は始まりから位置だけ先。
    #[test]
    fn a_cursor_splits_its_size(size: u32, at: u32, count: u32, start: u32) {
        let cursor = Cursor { at: at.min(size), size };
        prop_assert_eq!(cursor.left().checked_add(cursor.at), Some(size));
        let len = within(count, cursor.left().into());
        prop_assert!(len <= count && len <= cursor.left());
        prop_assert_eq!(cursor.advanced(len).checked_sub(cursor.at), Some(len));
        prop_assert_eq!(cursor.address(start).wrapping_sub(start), cursor.at);
    }

    /// 範囲の中の位置は元の流れの始まりからの和で、在る分は大きさも元の残りも超えない。
    #[test]
    fn a_stretch_places_its_positions(start: u32, size: u32, under: u32, at: u32, len: u32) {
        let stretch = Stretch { start: start.into(), size: size.into() };
        prop_assert_eq!(stretch.present(under.into()), under.checked_sub(start).map(|left| u64::from(left.min(size))));
        prop_assert_eq!(stretch.position(at.into()), u64::from(start).wrapping_add(u64::from(at)));
        prop_assert_eq!(advanced(at.into(), len), u64::from(at).wrapping_add(u64::from(len)));
        let part = Part { at: at.into(), size: size.into(), present: size.into() };
        prop_assert_eq!(part.left(), u64::from(size.saturating_sub(at)));
        prop_assert_eq!(skipped(usize::try_from(at).unwrap(), len), usize::try_from(u64::from(at).wrapping_add(u64::from(len))).ok());
    }
}
