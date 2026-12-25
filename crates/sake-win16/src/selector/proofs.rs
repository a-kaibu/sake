//! セレクターの表の Kani の証明。

use super::{Block, CAPACITY, Selector, TILE, Usage, place_of};
use core::num::NonZeroU32;

/// 配れるどの位置も、特権の要求を変えても同じ位置に戻る。LDT を指さない値は位置を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn selectors_name_their_place() {
    let (index, value): (usize, u16) = kani::any();
    match Selector::of(index) {
        Some(made) => {
            assert!(index < CAPACITY && made.get() & 7 == 7);
            let ring: u16 = kani::any();
            assert!(place_of(made.get() ^ (ring & 3)) == Some(index));
        }
        None => assert!(index >= CAPACITY),
    }
    match place_of(value) {
        Some(place) => assert!(value & 4 != 0 && place < CAPACITY),
        None => assert!(value & 4 == 0),
    }
}

/// 塊の中のどのバイトも、64 KiB ごとの記述子の、その中の位置で届く。塊の外へ届く記述子は無い。
#[kani::proof]
#[kani::unwind(1)]
fn tiles_cover_the_block() {
    let (base, length, index): (u32, NonZeroU32, u32) = kani::any();
    let end = u64::from(base) + u64::from(length.get());
    let Some(block) = Block::new(base, length, Usage::Data) else {
        assert!(end > 1 << 32);
        return;
    };
    assert!(end <= 1 << 32);
    match block.tile(index) {
        Some(made) => {
            assert!(u64::from(made.base) == u64::from(base) + u64::from(index) * u64::from(TILE));
            assert!(u64::from(made.base) + u64::from(made.last) + 1 == end && made.usage == Usage::Data);
        }
        None => assert!(u64::from(index) >= u64::from(length.get().div_ceil(TILE))),
    }
}
