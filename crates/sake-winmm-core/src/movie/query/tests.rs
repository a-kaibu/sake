use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use super::*;

const CLIP: &[u8] = include_bytes!("../../../../../guest/mpegdec/clip.mpg");

proptest! {
    /// 受ける値は単位の値に戻る。
    #[test]
    fn formats_follow_the_values(value: u32) {
        match TimeFormat::of(value) {
            Asked::Answer(format) => prop_assert_eq!(format.value(), value),
            Asked::Unsupported => prop_assert!(!matches!(value, 0 | 3..=8)),
            Asked::Unmeasured => prop_assert!((4..=8).contains(&value)),
        }
    }

    /// 旗は MCI_WAIT の有無で変わらず、長方形は大きさから。
    #[test]
    fn rectangles_follow_the_flags(flags: u32) {
        prop_assert_eq!(asks_a_rectangle(flags), asks_a_rectangle(flags | 2));
        let size = Movie::open(CLIP).map_err(|broken| TestCaseError::fail(format!("{broken:?}")))?.size();
        prop_assert_eq!(rectangle(size), [0, 0, 160, 120]);
    }

    /// 能力の答えは、音の有無で MCI_GETDEVCAPS_HAS_AUDIO だけが変わる。
    #[test]
    fn capabilities_answer_as_measured(item: u32) {
        if item != 2 {
            prop_assert_eq!(capability(item, true), capability(item, false));
        }
    }
}

#[test]
fn status_items_answer_as_measured() -> Result<(), sake_mpeg1::Broken> {
    let movie = Movie::open(CLIP)?;
    let at = Duration::from_nanos(0);
    let status = Status { movie: &movie, motion: Motion::Stopped { at }, at, format: TimeFormat::Frames };
    let answers: Vec<Option<u32>> = (1..=9).map(|item| status.item(item)).collect();
    assert_eq!(answers, [Some(45), Some(0), Some(1), Some(0x020D), Some(1), Some(3), Some(1), Some(1), None]);
    let status = Status { format: TimeFormat::Milliseconds, ..status };
    assert_eq!([status.item(1), status.item(6)], [Some(1516), Some(0)]);
    Ok(())
}
