use proptest::prelude::*;
use sake_image::Size;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::bitmap::{Bitmap, Held, Pixels};
use crate::lock::Locks;
use crate::encoder::tests::{ENCODER, FRAME, blank, kept, lent, table, writing};
use crate::encoder::Stage;
use crate::object::{Face, Object};

/// 源の番地。
const SOURCE: u32 = 0x400;
/// 矩形の番地。
const RECT: u32 = 0x1000;

proptest! {
    #[test]
    fn a_rectangle_is_cut_to_the_picture(x in 0_i32..8, y in 0_i32..8, width in 1_i32..16, height in 1_i32..8) {
        let source = Size { width: 8, height: 8 };
        let asked = Asked { x, y, width, height };
        let found = placed(asked, source, 4);
        let fits = width >= 4 && x <= 4;
        prop_assert_eq!(found.is_ok(), fits);
        if let Ok(Some(part)) = found {
            prop_assert_eq!(part.size.width, 4);
            prop_assert!(part.y.saturating_add(part.size.height) <= source.height);
        }
        prop_assert_eq!(placed(Asked { x: -1, ..asked }, source, 4), Err(Refusal::SourceRectMismatch));
        prop_assert_eq!(placed(Asked { y: 8, x: 0, width: 4, ..asked }, source, 4), Ok(None));
    }

    #[test]
    fn a_bitmap_source_is_written_row_by_row(width in 1_u32..6, height in 2_u32..6) {
        let mut objects = table(writing(Some(Stage::Open(Draft::default()))));
        let bitmap = Bitmap { size: Size { width, height }, format: Format::Bgr24, resolution: [0; 4], palette: None, locks: Locks::Free, pixels: Pixels::Held(Held { at: 0x2000, stride: 16 }) };
        objects.insert(Face::Bitmap, SOURCE, Object::Bitmap(bitmap));
        let mut memory = blank(RECT, 16);
        let args = (ComObject(FRAME), ComObject(SOURCE), Va::new(0));
        let Ok(Step::Ask(Wanted::Emit { header, at, bytes, .. }, next)) = WriteSource::start(lent(&mut objects, &mut memory), args) else {
            return Err(TestCaseError::fail("header"));
        };
        let pitch = width.saturating_mul(3).div_ceil(4).saturating_mul(4);
        prop_assert_eq!((header.len(), at, bytes.len()), (54, 54, 0));
        let mut step = WriteSource::resume(lent(&mut objects, &mut memory), next, Supplied::Done);
        for line in 0..height {
            let Ok(Step::Ask(Wanted::Row { rect, .. }, next)) = step else { return Err(TestCaseError::fail("row")) };
            prop_assert_eq!((rect.y, rect.size), (line, Size { width, height: 1 }));
            let row = vec![7; sake_num::host_len(width.saturating_mul(3))];
            let Ok(Step::Ask(Wanted::Emit { at, bytes, .. }, next)) = WriteSource::resume(lent(&mut objects, &mut memory), next, Supplied::Row(row)) else {
                return Err(TestCaseError::fail("emit"));
            };
            let below = height.saturating_sub(line).saturating_sub(1);
            prop_assert_eq!(at, u64::from(below.saturating_mul(pitch).saturating_add(54)));
            prop_assert_eq!(u32::try_from(bytes.len()).ok(), Some(pitch));
            step = WriteSource::resume(lent(&mut objects, &mut memory), next, Supplied::Done);
        }
        let Ok(Step::Ask(Wanted::Notice(Notice::Format), next)) = step else { return Err(TestCaseError::fail("notice")) };
        let done = matches!(WriteSource::resume(lent(&mut objects, &mut memory), next, Supplied::Done), Ok(Step::Done(_)));
        prop_assert!(done);
        let mut state = lent(&mut objects, &mut memory);
        let encoding = state.encoding(ENCODER).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(kept(encoding.stage().and_then(|stage| stage.draft()))?.written, height);
    }
}
