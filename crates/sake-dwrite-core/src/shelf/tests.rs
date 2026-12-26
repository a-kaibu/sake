use super::{bytes, Shelf, Word};
use proptest::prelude::*;

/// 区画の中の位置は、置いた番地を足した番地になる。奇数個の単位の後ろは 0 で埋まる。
#[test]
fn places_follow_the_base() -> Result<(), &'static str> {
    let mut shelf = Shelf::default();
    let units = shelf.put_units(&[0x61, 0x62, 0x63]).ok_or("単位の並び")?;
    let words = shelf.put(&[Word::Value(7), Word::Place(units)]).ok_or("語の並び")?;
    let base = 0x1000_u32;
    assert_eq!((units.based(base), units.unit(2).map(|unit| unit.based(base)), words.based(base), shelf.size()), (0x1000, Some(0x1004), 0x1008, Some(16)));
    assert_eq!(shelf.based(base), [0x61, 0, 0x62, 0, 0x63, 0, 0, 0, 7, 0, 0, 0, 0, 0x10, 0, 0]);
    Ok(())
}

proptest! {
    /// 置いた単位の並びは 4 バイトの境から始まり、番地に置いた中身の、その位置にそのまま並ぶ。
    #[test]
    fn put_units_keeps_every_unit(runs in proptest::collection::vec(proptest::collection::vec(any::<u16>(), 0..6), 0..5), base: u32) {
        let mut shelf = Shelf::default();
        let places: Vec<_> = runs.iter().map(|units| shelf.put_units(units).unwrap()).collect();
        let bytes = shelf.based(base);
        prop_assert_eq!(shelf.size().map(|size| usize::try_from(size).ok()), Some(Some(bytes.len())));
        for (units, place) in runs.iter().zip(places) {
            for (at, unit) in units.iter().enumerate() {
                let offset = usize::try_from(place.unit(at).unwrap().based(base).wrapping_sub(base)).unwrap();
                prop_assert_eq!(&bytes[offset..offset.strict_add(2)], &unit.to_le_bytes());
            }
        }
    }

    /// 置いた語の位置は、番地に置くと、番地とその位置の和。
    #[test]
    fn a_place_word_points_into_the_shelf(before in proptest::collection::vec(any::<u32>(), 0..5), base: u32) {
        let mut shelf = Shelf::default();
        let first = shelf.put(&before.iter().copied().map(Word::Value).collect::<Vec<_>>()).unwrap();
        let pointer = shelf.put(&[Word::Place(first)]).unwrap();
        let bytes = shelf.based(base);
        let offset = usize::try_from(pointer.based(0)).unwrap();
        prop_assert_eq!(&bytes[offset..offset.strict_add(4)], &first.based(base).to_le_bytes());
    }

    #[test]
    fn the_size_is_the_product(count in 0_u32..100_000, each in 0_usize..64) {
        prop_assert_eq!(bytes(count, each), Some(usize::try_from(count).unwrap().strict_mul(each)));
        prop_assert_eq!(bytes(u32::MAX, usize::MAX), None);
    }
}
