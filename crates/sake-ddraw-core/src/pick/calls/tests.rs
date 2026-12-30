use proptest::prelude::*;

use super::*;
use crate::borrow::bench::{DATA, OUT, THIS, memory, poke, run, word};
use crate::device7::tests::devices;
use crate::devices::Rasterizer;

proptest! {
    #[test]
    fn ddraw_pick_records_answer_their_count(room in 0_u32..8) {
        let (mut table, mut memory) = (devices(Rasterizer::Rgb, true), memory());
        poke(&mut memory, DATA, &room.to_le_bytes());
        prop_assert_eq!(run(&mut table, &mut memory, |s| get_pick_records(s, (THIS, DATA, OUT))).unwrap().value, DD_OK);
        prop_assert_eq!(word(&mut memory, DATA), 0);
    }
}
