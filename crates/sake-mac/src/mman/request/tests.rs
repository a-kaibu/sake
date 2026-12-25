//! 引数の形を広い整数で数え直し、置き方を順に並べた条件と比べる。

use proptest::prelude::*;

use super::{Placement, Shape, Unplaceable, placement, shape};
use crate::mman::Request;

const PAGE: u128 = 4096;
const WIDTH: u128 = 1 << 64;

/// 端の近くの数。
fn edge() -> impl Strategy<Value = u64> {
    prop_oneof![
        4 => 0_u64..20_000,
        2 => (0_u64..20_000).prop_map(|below| u64::MAX.saturating_sub(below)),
        2 => (0_u64..20_000).prop_map(|near| (1_u64 << 32).saturating_add(near).saturating_sub(10_000)),
        1 => any::<u64>(),
    ]
}

/// 知っている旗の一つずつと、知らない旗。
fn flags() -> impl Strategy<Value = u32> {
    let one = prop_oneof![Just(0_u32), Just(1), Just(2), Just(0x10), Just(0x1000), Just(0x2000), Just(0x4000), Just(0x8000), Just(0x8_0000), Just(0x10_0000), Just(4)];
    prop_oneof![4 => prop::collection::vec(one, 0..4).prop_map(|bits| bits.into_iter().fold(0, |all, bit| all | bit)), 1 => any::<u32>()]
}

fn request() -> impl Strategy<Value = Request> {
    let fd = prop_oneof![3 => Just(-1), 1 => Just(0x1_0000), 1 => Just(0x0100_0000), 1 => Just(2), 1 => any::<i32>()];
    (edge(), edge(), flags(), fd, edge()).prop_map(|(at, size, flags, fd, offset)| Request { at, size, protection: 0, flags, fd, offset })
}

/// 広い整数で数えた形。
fn wide(request: &Request) -> Option<(u128, u128, u128, u128)> {
    let (at, size, offset, flags) = (u128::from(request.at), u128::from(request.size), u128::from(request.offset), request.flags);
    let within = offset % PAGE;
    let from = offset.saturating_sub(within);
    let bytes = size.saturating_add(within).div_ceil(PAGE).saturating_mul(PAGE);
    let start = at.saturating_add(WIDTH).saturating_sub(within) % WIDTH;
    let anonymous = flags & 0x1000 != 0;
    let tag = request.fd.cast_unsigned();
    // (長さが 0 なら、ファイルの中の終わりは見ない)
    let fits = bytes < WIDTH && (size == 0 || from.saturating_add(bytes) < WIDTH);
    let known = flags & !0x000E_F7F3 == 0 && !(anonymous && flags & 0x6000 != 0);
    let placed = flags & 0x10 == 0 || start.is_multiple_of(PAGE) && start.saturating_add(bytes) < WIDTH;
    let tagged = !anonymous || tag == u32::MAX || tag & !0xFF01_0006 == 0;
    (fits && known && placed && tagged).then_some((within, from, bytes, start))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_shape_is_what_the_wide_count_says(request in request()) {
        let read = shape(&request).map(|shape| {
            assert_eq!((shape.anonymous, shape.fixed), (request.flags & 0x1000 != 0, request.flags & 0x10 != 0));
            (u128::from(shape.within), u128::from(shape.from), u128::from(shape.bytes), u128::from(shape.start))
        });
        prop_assert_eq!(read, wide(&request));
    }
}

/// 置き方を決める順。
#[test]
fn placement_is_decided_in_order() {
    const HIGH: u64 = 1 << 33;
    let decide = |at: u64, size: u64, flags: u32, fd: i32| {
        let request = Request { at, size, protection: 0, flags, fd, offset: 0 };
        placement(&request, &shape(&request).unwrap(), HIGH)
    };
    let (anonymous, fixed, low) = (0x1000, 0x10, 0x8000);
    assert_eq!(decide(HIGH, 0, anonymous | fixed, 0x1_0000), Ok(Placement::Nothing));
    assert_eq!(decide(4096, 4096, anonymous | fixed, 0x1_0000), Err(Unplaceable::NoMemory));
    // 大きなページの印は、ファイルの無い対応づけだけのもの
    assert_eq!(decide(HIGH, 4096, 0, 0x1_0000), Ok(Placement::Above(HIGH)));
    assert_eq!(decide(4096, 4096, anonymous | fixed, -1), Err(Unplaceable::LowAddress));
    assert_eq!(decide(4096, 4096, anonymous, -1), Err(Unplaceable::LowAddress));
    assert_eq!(decide(0, 4096, anonymous | low, -1), Err(Unplaceable::LowAddress));
    assert_eq!(decide(0, 4096, anonymous, -1), Ok(Placement::Above(0)));
    assert_eq!(decide((1 << 32) - 4096, 4096, anonymous, -1), Err(Unplaceable::LowAddress));
    assert_eq!(decide(1 << 32, 4096, anonymous, -1), Ok(Placement::Above(1 << 32)));
    assert_eq!(decide(HIGH - 4096, 4096, anonymous | fixed, -1), Err(Unplaceable::PageZero));
    assert_eq!(decide(HIGH - 4096, 4096, anonymous, -1), Ok(Placement::Above(HIGH - 4096)));
    assert_eq!(decide(HIGH, 4096, anonymous | fixed | low, -1), Err(Unplaceable::NoMemory));
    assert_eq!(decide(HIGH, 4096, anonymous | fixed, -1), Ok(Placement::Fixed(HIGH)));
}

#[test]
fn a_fixed_place_starts_where_the_offset_leaves_it() {
    let request = Request { at: (1 << 33) + 100, size: 1, protection: 0, flags: 0x10, fd: 3, offset: 100 };
    assert_eq!(shape(&request), Some(Shape { within: 100, from: 0, bytes: 4096, anonymous: false, fixed: true, start: 1 << 33 }));
}

/// 乱数では当たりにくい端と、旗と印の一つずつ。
#[test]
fn the_edges_of_a_shape() {
    let read = |request: Request| (shape(&request).is_some(), wide(&request).is_some());
    let base = Request { at: 0, size: 4096, protection: 0, flags: 0, fd: -1, offset: 0 };
    // 長さが 0 なら、ファイルの中の終わりが回ってもよい
    assert_eq!(read(Request { size: 0, offset: u64::MAX, ..base }), (true, true));
    assert_eq!(read(Request { size: 1, offset: u64::MAX, ..base }), (false, false));
    // 決まった番地は、終わりが回らない所まで
    let top = u64::MAX - 4095;
    assert_eq!(read(Request { at: top, flags: 0x10, ..base }), (false, false));
    assert_eq!(read(Request { at: top - 4096, flags: 0x10, ..base }), (true, true));
    for bit in 0..32 {
        let flags = Request { flags: 1 << bit, ..base };
        assert_eq!(shape(&flags).is_some(), wide(&flags).is_some(), "旗 {bit}");
        let tag = Request { flags: 0x1000, fd: (1_u32 << bit).cast_signed(), ..base };
        assert_eq!(shape(&tag).is_some(), wide(&tag).is_some(), "印 {bit}");
    }
}
