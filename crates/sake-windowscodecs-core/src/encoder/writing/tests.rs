use proptest::prelude::*;
use sake_image::Size;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::encoder::tests::{ENCODER, FRAME, blank, kept, lent, table, writing};
use crate::encoder::{Chosen, Pixel, Stage};

const DATA: u32 = 0x1000;

fn draft(width: u32, height: u32, written: u32) -> Draft {
    Draft { size: Some(Size { width, height }), pixel: Some(Chosen::Bmp(Pixel::Bgra32)), written, ..Draft::default() }
}

proptest! {
    #[test]
    fn rows_are_placed_from_the_bottom(width in 1_u32..20, height in 1_u32..20, count in 1_u32..20) {
        prop_assume!(count <= height);
        let stride = width.saturating_mul(4);
        let lines = Lines { count, stride, size: stride.saturating_mul(count) };
        let placed = kept(placing(&draft(width, height, 0), lines))?;
        let below = height.saturating_sub(count);
        prop_assert_eq!(placed.at, u64::from(placed.layout.offset.saturating_add(below.saturating_mul(stride))));
        prop_assert_eq!(placed.taken, stride);
        let more = Lines { count: height.saturating_add(1), stride, size: u32::MAX };
        prop_assert_eq!(placing(&draft(width, height, 0), more), Err(Refusal::TooManyLines));
        let short = Lines { count, stride, size: 0 };
        prop_assert_eq!(placing(&draft(width, height, 0), short), Err(Refusal::InsufficientBuffer));
    }

    #[test]
    fn rows_are_written_bottom_up(top in any::<[u8; 4]>(), bottom in any::<[u8; 4]>()) {
        let mut objects = table(writing(Some(Stage::Open(draft(1, 2, 0)))));
        let mut memory = blank(DATA, 8);
        memory.extend((DATA..).zip(top.into_iter().chain(bottom)));
        let args = (ComObject(FRAME), DataLength(2), DataLength(4), DataLength(8), Va::new(DATA));
        let Ok(Step::Ask(Wanted::Emit { tap: _, header, at, bytes }, next)) = WritePixels::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("emit"));
        };
        prop_assert_eq!(header.len(), 54);
        prop_assert_eq!(at, 54);
        prop_assert_eq!(bytes, [bottom, top].concat());
        let done = matches!(WritePixels::resume(lent(&mut objects, &mut memory), next, Supplied::Done), Ok(Step::Done(_)));
        prop_assert!(done);
        let mut state = lent(&mut objects, &mut memory);
        let encoding = state.encoding(ENCODER).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let written = kept(encoding.stage().and_then(|stage| stage.draft()))?.written;
        prop_assert_eq!(written, 2);
    }
}
