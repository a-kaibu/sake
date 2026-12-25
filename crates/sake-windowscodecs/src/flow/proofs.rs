//! 流れの位置の性質。Windows 実機との照合は guest/wicstream.c。

use sake_windowscodecs_core::refusal::Refusal;
use super::super::stream::joined;
use super::{Origin, Part, in_memory, moved, present, within};

/// 任意の起点。
fn any_origin() -> Origin {
    match kani::any::<u8>() % 3 {
        0 => Origin::Start,
        1 => Origin::Here,
        _ => Origin::End,
    }
}

/// 位置 `at`・大きさ `size` の流れの、`origin` の指す位置。
fn base_of(origin: Origin, at: u64, size: u64) -> u64 {
    match origin {
        Origin::Start => 0,
        Origin::Here => at,
        Origin::End => size,
    }
}

/// 全ての位置・大きさ・移動量で: 動いた先は 128 ビットの足し算と同じで、メモリの流れは大きさ以下、一部の流れは在る分以下に収まる。
/// 断りの種類は、負か大きすぎる位置と、終わりより先で違う。
#[kani::proof]
#[kani::unwind(9)]
fn wic_stream_moves() {
    let (origin, by): (Origin, i64) = (any_origin(), kani::any());
    assert_eq!(Origin::of(origin.word()), Ok(origin));
    let word: u32 = kani::any();
    assert_eq!(Origin::of(word).is_ok(), word < 3);
    let (at, size): (u64, u64) = (kani::any(), kani::any());
    let base = base_of(origin, at, size);
    let sum = i128::from(base) + i128::from(by);
    let fits = sum >= 0 && sum < 1 << 63;
    assert_eq!(moved(base, by).map(i128::from), if fits { Some(sum) } else { None });

    let (low, high): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(joined(low, high), u64::from(low) | u64::from(high) << 32);

    let (start, under): (u64, u64) = (kani::any(), kani::any());
    let there = present(start, size, under);
    assert_eq!(there.is_none(), start > under);
    let there = there.unwrap_or(0);
    assert!(there <= size && (there == size || start > under || there == under - start));
    let part = Part { at, size, present: there };
    match part.sought(origin, by) {
        Ok(to) => assert!(to <= there && (i128::from(to) == sum || (origin == Origin::End && there < size && to == there))),
        Err(refusal) => assert_eq!(refusal, if fits { Refusal::ValueOutOfRange } else { Refusal::ValueOverflow }),
    }

    let (count, left): (u32, u64) = (kani::any(), kani::any());
    assert_eq!(u64::from(within(count, left)), left.min(u64::from(count)));
}

/// 全ての 32 ビットの位置と大きさで: メモリの流れの動いた先は大きさ以下で、2^32 以上か負なら `ValueOverflow`、終わりより先なら `InvalidArgument`。
#[kani::proof]
#[kani::unwind(3)]
fn wic_memory_stream_moves() {
    let (origin, by): (Origin, i64) = (any_origin(), kani::any());
    let (at, size): (u32, u32) = (kani::any(), kani::any());
    let sum = i128::from(base_of(origin, at.into(), size.into())) + i128::from(by);
    let expected = if !(0..1 << 32).contains(&sum) {
        Err(Refusal::ValueOverflow)
    } else if sum > i128::from(size) {
        Err(Refusal::InvalidArgument)
    } else {
        Ok(sum)
    };
    assert_eq!(in_memory(origin, by, at, size).map(i128::from), expected);
}
