use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Extent, Flags, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{get_character_placement_w, kerned};
use crate::lettering::Lettered;
use crate::lettering::tests::Bare;
use crate::testing::Placed;

proptest! {
    #[test]
    fn kerned_ends_add_up_the_kerns(pairs in proptest::collection::vec((0i32..40, -5i32..5), 0..20)) {
        let (steps, kerns): (Vec<i32>, Vec<i32>) = pairs.iter().copied().unzip();
        let running = |values: &[i32]| -> Vec<i32> { (1..=values.len()).map(|to| values.iter().take(to).sum()).collect() };
        let both: Vec<i32> = pairs.iter().map(|(step, kern)| step.wrapping_add(*kern)).collect();
        prop_assert_eq!(kerned(&running(&steps), &kerns), Some(running(&both)));
    }
}

proptest! {
    /// DC の無い所では何も書かない: 字の数が 0 なら ERROR_INVALID_PARAMETER で、他は断る。
    #[test]
    fn nothing_is_placed_without_a_dc(live: u32, dc: u32, units in proptest::collection::vec(any::<u16>(), 0..8), extent: i32, flags: u32) {
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut memory = Placed((0x1000..).zip(bytes).collect());
        let before = memory.0.clone();
        let mut fonts = Bare(live);
        let lent = Lettered { fonts: &mut fonts, guest: Guest::sole(&mut memory), code_page: CodePage::Western };
        let count = u32::try_from(units.len()).unwrap();
        let found = get_character_placement_w(lent, (Hdc(dc), Va::new(0x1000), DataLength(count), Extent(extent), Va::new(0), Flags(flags)));
        let known = flags == 0x10_0000 || flags & !0x1A == 0;
        match found {
            Ok(answer) => prop_assert!(known && count == 0 && answer == Answer::fail(WinError::INVALID_PARAMETER, 0)),
            Err(_) => prop_assert!(!known || count != 0),
        }
        prop_assert_eq!(memory.0, before);
    }
}
