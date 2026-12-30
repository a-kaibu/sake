use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;

use super::*;
use crate::borrow::bench::{DATA, OUT, SIZE, THIS, memory, run, word};
use crate::device7::tests::devices;
use crate::devices::Rasterizer;

proptest! {
    #[test]
    fn ddraw_sphere_visibility_writes_one_word_a_sphere(count in 0_u32..4, flags: u32) {
        let (mut table, mut memory) = (devices(Rasterizer::Rgb, false), memory());
        let done = run(&mut table, &mut memory, |s| compute_sphere_visibility(s, (THIS, DATA, SIZE, DataLength(count), Flags(flags), OUT))).unwrap();
        prop_assert_eq!(done.value, DD_OK);
        prop_assert_eq!(word(&mut memory, Va::new(0x400 + 4 * 4)), 0);
        prop_assert!(run(&mut table, &mut memory, |s| compute_sphere_visibility(s, (ComObject(0), DATA, SIZE, DataLength(count), Flags(flags), OUT))).is_err());
    }
}
