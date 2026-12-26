//! 流れの位置の計算を、64 ビットの足し算の模型と突き合わせる。

use proptest::prelude::*;

use super::{Block, Origin, Place};

/// 端の値を多く含む数。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..64, any::<u32>(), (0u32..64).prop_map(|back| u32::MAX.wrapping_sub(back))]
}

proptest! {
    /// 進めた位置は 64 ビットで足した値で、32 ビットに収まらないときだけ拒む。読めるだけ読んで進めた位置は、終わりを越えない。
    #[test]
    fn moving_is_adding(at in number(), size in number(), len in number()) {
        let place = Place { at, size };
        prop_assert_eq!(place.after(len), u32::try_from(u64::from(at).saturating_add(u64::from(len))).ok());
        let read = place.readable(len);
        prop_assert!(read == 0 || place.after(read).is_some_and(|end| end <= size));
    }

    /// 流れより小さいブロックだけを拒み、受けた番地はブロックの始まりから位置だけ離れている。
    #[test]
    fn a_place_is_inside_its_block(at in number(), size in number(), start in number(), room in number()) {
        let found = Place { at, size }.inside(Block { start, size: room });
        prop_assert_eq!(found.is_some(), room >= size);
        prop_assert!(found.is_none_or(|address| address.wrapping_sub(start) == at));
    }

    /// 今の位置を起点にしたときだけ、答えが位置で変わる。
    #[test]
    fn only_the_current_origin_looks_at_the_place(origin in 0u32..5, at in number(), size in number(), by in any::<i32>()) {
        let origin = Origin(origin);
        let same = Place { at, size }.moved(origin, by) == Place { at: 0, size }.moved(origin, by);
        prop_assert!(same || origin.from_here());
    }
}
