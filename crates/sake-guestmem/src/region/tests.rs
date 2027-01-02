//! 領域の試験。

use super::{BlockRegion, FIRST, LinearRegion, Region, SECOND, VecRegion};

#[test]
fn views_match_the_bytes_that_can_be_read() {
    let mut linear = LinearRegion::default();
    let mut owned = VecRegion::default();
    let regions: [&mut dyn Region; 2] = [&mut linear, &mut owned];
    for region in regions {
        region.reserve(5).unwrap();
        assert!(region.write(0, b"sake!"));
        assert_eq!(region.view(1, 3), Some(&b"ake"[..]));
        assert_eq!(region.view(5, 0), Some(&[][..]));
        assert_eq!(region.view(3, 3), None);
        assert_eq!(region.view(1, usize::MAX), None);
        assert_eq!(region.view(u64::MAX, 1), None);
        assert!(region.write(1, b"ail"));
        assert_eq!(region.view(0, 5), Some(&b"sail!"[..]));
    }
}

/// 初めの大きさを超えた線形メモリの領域は次の大きさを一度に取り、中身と増えた所の 0 は変わらない。
#[test]
fn a_linear_region_past_the_first_size_takes_the_second_at_once() {
    let mut region = LinearRegion::default();
    region.reserve(4096).unwrap();
    assert!(region.write(0, b"sake!"));
    region.reserve(u64::try_from(FIRST).unwrap() + 1).unwrap();
    assert_eq!(region.0.bytes.capacity(), SECOND);
    assert_eq!(region.view(0, 5), Some(&b"sake!"[..]));
    assert_eq!(region.view(u64::try_from(FIRST).unwrap(), 1), Some(&[0][..]));
}

/// 頁ずつ伸ばしても、全体を写す回数は大きさの対数で済み、中身と増えた所の 0 は変わらない。
#[test]
fn growing_by_pages_moves_the_bytes_a_few_times() {
    let mut region = VecRegion::default();
    let (mut room, mut moves) = (0, 0);
    for page in 0u64..4096 {
        let (start, end) = (page * 4096, (page + 1) * 4096);
        region.reserve(end).unwrap();
        assert_eq!(region.bytes.len(), usize::try_from(end).unwrap());
        if region.bytes.capacity() != room {
            (room, moves) = (region.bytes.capacity(), moves + 1);
        }
        let mut fresh = [1; 4096];
        assert!(region.read(start, &mut fresh) && fresh == [0; 4096]);
        assert!(region.write(start, &page.to_le_bytes()));
    }
    assert!(moves <= 13, "{moves} 回写した");
    for page in 0u64..4096 {
        let mut kept = [0; 8];
        assert!(region.read(page * 4096, &mut kept));
        assert_eq!(kept, page.to_le_bytes());
    }
}

/// 取れない長さは拒み、長さも中身も変えない。
#[test]
fn a_length_that_cannot_be_held_changes_nothing() {
    let mut region = VecRegion::default();
    region.reserve(4).unwrap();
    assert!(region.write(0, &[1, 2, 3, 4]));
    assert!(region.reserve(u64::MAX).is_err());
    assert_eq!(region.bytes, [1, 2, 3, 4]);
}

/// 線形メモリの中の領域は、初めに取った大きさまで動かない。
#[test]
fn a_linear_region_stays_in_place_up_to_its_first_room() {
    let mut region = LinearRegion::default();
    region.reserve(1).unwrap();
    let (place, base) = (region.0.bytes.as_ptr(), region.base());
    for len in [4096, 1 << 20, u64::try_from(FIRST).unwrap()] {
        region.reserve(len).unwrap();
        assert_eq!((region.0.bytes.as_ptr(), region.base()), (place, base));
    }
}
