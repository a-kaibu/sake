//! 写し方の性質。

use proptest::prelude::*;

use super::{CHUNK, LANE, Overlap, Pair, Progress, Writing, arranged, can_query, chunk_left, smeared, step, writing};

/// 読む塊と書く塊の離れる重なり (80 バイト以上) は、写し元の始めの `ahead` バイトを繰り返す。重ならなければそのまま。
#[test]
fn far_overlaps_repeat_the_first_bytes() {
    let source: Vec<u8> = (0..=250_u8).cycle().take(0x237).collect();
    for skew in 0..LANE {
        for ahead in [80, 81, 100, 0x200, 0x237, 0x300] {
            let repeated: Vec<u8> = source.iter().copied().take(ahead).cycle().take(source.len()).collect();
            assert_eq!(smeared(&source, Overlap { ahead, skew }), repeated, "{skew} {ahead}");
        }
    }
}

/// 16 バイト後ろへの写しは、終わりの塊より前では次の塊を先に読んでいるので、写し元がそのまま残る (guest/pagemarks.golden の smear)。
#[test]
fn near_overlaps_read_ahead_until_the_tail() {
    let source: Vec<u8> = (0..32_u8).flat_map(|lane| [lane; LANE]).collect();
    let lanes: Vec<u8> = smeared(&source, Overlap { ahead: LANE, skew: 0 }).chunks(LANE).filter_map(|lane| lane.first().copied()).collect();
    assert_eq!(lanes, (0..=28).chain([28, 28, 28]).collect::<Vec<u8>>());
}

proptest! {
    /// 重ならない写しは写し元のまま、次に読む長さとまとまりは残りを超えず、見張りのある実行のページは書かない。
    #[test]
    fn copies_stay_within_bounds(source in proptest::collection::vec(any::<u8>(), 32..600), from in any::<u32>(), back in 0_u32..1000, rest in 0usize..200, size in any::<u32>(), done in any::<u32>(), protect in any::<u32>(), access in any::<u32>()) {
        let to = from.wrapping_sub(back);
        prop_assert_eq!(&arranged(source.clone(), Pair { from, to }), &source);
        prop_assert_eq!(&smeared(&source, Overlap { ahead: source.len(), skew: 0 }), &source);
        prop_assert_eq!(arranged(source.clone(), Pair { from: to, to: from }).len(), source.len());
        prop_assert!(step(rest) <= rest);
        let next = chunk_left(Progress { size, done });
        prop_assert!(next <= CHUNK);
        prop_assert_eq!(writing(protect | 0x100) == Writing::Skipped, matches!(writing(protect & !0x100), Writing::Opened | Writing::Skipped));
        prop_assert_eq!(can_query(access), access & 0x28 == 0x28 || access & 0x1400 != 0);
    }
}
