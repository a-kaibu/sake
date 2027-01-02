use std::ops::Range;

use proptest::prelude::*;

use super::{Block, Flag, Share, shared_among};

/// 重ならない範囲の並び (ページの番号の印から作る)。
fn ranges(marks: &[bool]) -> Vec<Range<u64>> {
    let mut found: Vec<Range<u64>> = Vec::new();
    for (page, &mark) in (0_u64..).zip(marks) {
        if !mark {
            continue;
        }
        let start = page.saturating_mul(4096);
        match found.last_mut() {
            Some(last) if last.end == start => last.end = last.end.saturating_add(4096),
            _ => found.push(start..start.saturating_add(4096)),
        }
    }
    found
}

proptest! {
    #[test]
    fn shares_match_counting_every_page(own in prop::collection::vec(any::<bool>(), 8), others in prop::collection::vec(prop::collection::vec(any::<bool>(), 8), 0..4)) {
        let mine = ranges(&own);
        let mut all = mine.clone();
        all.extend(others.iter().flat_map(|marks| ranges(marks)));
        let (mut shared, mut alone, mut fine) = (0_u64, 0_u64, 0_u64);
        for (page, &held) in own.iter().enumerate() {
            if !held {
                continue;
            }
            let mut holders = 1_u64;
            for marks in &others {
                if marks.get(page) == Some(&true) {
                    holders = holders.saturating_add(1);
                }
            }
            if holders > 1 {
                shared = shared.saturating_add(4096);
            } else {
                alone = alone.saturating_add(4096);
            }
            fine = fine.saturating_add((4096_u64 << 12).checked_div(holders).unwrap_or(0));
        }
        let share = shared_among(&mine, &all);
        prop_assert_eq!(share, Share { shared, own: alone, proportional: fine >> 12 });
        prop_assert_eq!(share.resident(), shared.saturating_add(alone));
    }
}

/// 三つで分け合う三ページは、ページごとに切り捨てて足すので 12 KiB の三分の一に一バイト足りない (Linux の `smaps_account`)。
#[test]
fn a_third_is_rounded_down_page_by_page() {
    let mine = ranges(&[true; 3]);
    let all = [mine.clone(), mine.clone(), mine.clone()].concat();
    assert_eq!(shared_among(&mine, &all).proportional, 4095);
}

/// 本物の Linux の `/proc/self/smaps` の一つの範囲と同じ欄と幅。
#[test]
fn a_block_is_written_like_linux() {
    let block = Block { size: 12288, share: Share { shared: 0, own: 8192, proportional: 8192 }, anonymous: true, locked: false, flags: vec![Flag::Accounted, Flag::Read, Flag::MayRead] };
    let text = String::from_utf8(block.text()).unwrap();
    assert!(text.starts_with("Size:                 12 kB\nKernelPageSize:        4 kB\nMMUPageSize:           4 kB\nRss:                   8 kB\n"));
    assert!(text.contains("\nPrivate_Dirty:         8 kB\n"));
    assert!(text.ends_with("\nLocked:                0 kB\nTHPeligible:           0\nVmFlags: rd mr ac \n"));
}
