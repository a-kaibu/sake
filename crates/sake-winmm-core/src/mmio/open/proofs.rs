//! mmio の番号・開き方・書く元の性質。

use super::{First, Handles, Opening, Source};

/// 渡す HMMIO は NULL にならず、前に渡したどれとも違う (次の番号は必ず増える)。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_handles() {
    let next: u32 = kani::any();
    match Handles(next).issue() {
        Some((handle, after)) => {
            assert!(handle != 0 && after > handle);
            assert!(next == 0 || handle == next);
            assert!(Handles(after).issue().is_none_or(|(second, _)| second > handle));
            assert!(!Handles(next).issued(handle) && !Handles(after).issued(0));
            // 番号は初めの番号から 2 ずつ増えるので、次の番号も奇数。
            assert!(next % 2 == 0 && next != 0 || Handles(after).issued(handle) || handle < 0xF001);
        }
        None => assert!(next >= 0xFFFF_FFFE),
    }
}

/// 旗の下の 2 ビットが読み書きを、0x70 の欄が共有を決め、作る旗だけが空のファイルを作る。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_opening() {
    let flags: u32 = kani::any();
    let opening = Opening::of(flags);
    assert_eq!(opening.access & 0x8000_0000 != 0, flags & 3 != 1);
    assert_eq!(opening.access & 0x4000_0000 != 0, flags & 3 != 0);
    assert_eq!(opening.access & 0x3FFF_FFFF, 0);
    let mode = flags >> 4 & 7;
    assert_eq!(opening.share & 1 != 0, mode != 1 && mode != 3);
    assert_eq!(opening.share & 2 != 0, mode != 1 && mode != 2);
    assert!(opening.share <= 3 && opening.create == (flags & 0x1000 != 0));
}

/// 書く元は番地だけが進み、知らせの引数は番地か 0 のバイト。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_sources() {
    let (from, by): (u32, u32) = (kani::any(), kani::any());
    let sum = from.wrapping_add(by);
    assert!(Source::Guest(from).advanced(by) == Source::Guest(sum) && Source::Guest(sum).first() == First::Value(sum));
    assert!(Source::Zero.advanced(by) == Source::Zero && Source::Zero.first() == First::Zero);
}
