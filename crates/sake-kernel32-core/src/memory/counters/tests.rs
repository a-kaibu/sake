use super::{Counters, Width, bytes, versions};
use proptest::prelude::*;

/// `at` から始まる 32 ビットの欄。
fn word(out: &[u8], at: usize) -> Option<u32> {
    out.get(at..at.checked_add(4)?).and_then(|four| four.try_into().ok()).map(u32::from_le_bytes)
}

proptest! {
    #[test]
    fn the_newest_version_that_fits_is_written(cb in prop_oneof![0u32..120, any::<u32>()], wide: bool, faults: u32, working: u64, over in 0u64..1000) {
        let width = if wide { Width::Eight } else { Width::Four };
        let counters = Counters { faults, working, peak_working: working.saturating_add(over) };
        let fitting = versions(width).into_iter().rev().find(|&version| u32::try_from(version).is_ok_and(|version| version <= cb));
        let out = bytes(counters, width, cb);
        prop_assert_eq!(out.as_ref().map(Vec::len), fitting);
        if let Some(out) = out {
            prop_assert_eq!(word(&out, 0), u32::try_from(out.len()).ok());
            prop_assert_eq!(word(&out, 4), Some(faults));
            let size = width.bytes();
            let working_at = 8usize.saturating_add(size);
            if wide {
                prop_assert_eq!(out.get(working_at..working_at.saturating_add(8)), Some(&working.to_le_bytes()[..]));
            } else {
                let low = u32::try_from(working).unwrap_or(u32::MAX);
                prop_assert_eq!(word(&out, working_at), Some(low));
            }
        }
    }
}
