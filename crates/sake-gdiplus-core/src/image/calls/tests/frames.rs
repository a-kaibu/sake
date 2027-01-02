//! コマの次元とプロパティの関数。GIF はコマの数と項目を答え、他の番号は PropertyNotFound。

use sake_gdiplus_rules::frames::{Animation, Item};
use sake_winapi::args::{Index, Number};

use super::write::world;
use super::*;
use crate::image::frames::{SelectFrame, dimension_count, dimension_list, frame_count, property_count, property_ids, property_item, property_size};

/// 時間の次元の GUID。
const TIME_GUID: [u32; 4] = [0x6aed_bd6d, 0x418a_3fb5, 0x457f_a683, 0x72c8_9d22];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_gif_tells_its_frames_and_items(count in 1_u32..6, value in prop::collection::vec(any::<u8>(), 0..8), missing: bool) {
        let mut world = world(1, Status::WrongState, false).ok_or_else(|| TestCaseError::fail("絵を作れない"))?;
        let item = Item { id: 0x5100, kind: 1, value: value.clone() };
        for sheet in world.sheets.held.values_mut() {
            sheet.raw = RawFormat::Gif;
            sheet.animation = Some(Animation { count, frames: vec![vec![0; 36]; 2], items: vec![item.clone()] });
        }
        let image = GpImage(9);
        let (out, guid) = (Va::new(BASE), Va::new(BASE.wrapping_add(16)));
        prop_assert!(world.memory.put_words(guid.get(), &TIME_GUID).is_some());
        prop_assert_eq!(dimension_count(world.state(), (image, out)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.told(0), Some(1));
        prop_assert_eq!(dimension_list(world.state(), (image, out, Number(2))), Ok(status(Status::Win32Error)));
        prop_assert_eq!(dimension_list(world.state(), (image, out, Number(1))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.told(0), Some(TIME_GUID[0]));
        prop_assert_eq!(frame_count(world.state(), (image, guid, out)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.told(0), Some(count));
        let step = <SelectFrame as Operation>::start(world.state(), (image, guid, Index(count))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert!(matches!(step, Step::Done(answered) if answered.value == Status::Win32Error.code()));

        let mut first = status(Status::Ok);
        first.error = Some(WinError::SUCCESS);
        prop_assert_eq!(property_count(world.state(), (image, out)), Ok(first));
        prop_assert_eq!(world.told(0), Some(1));
        prop_assert_eq!(property_ids(world.state(), (image, Number(1), out)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.told(0), Some(0x5100));
        let id = Number(if missing { 0x999 } else { 0x5100 });
        let size = u32::try_from(value.len()).ok().and_then(|length| length.checked_add(16)).ok_or_else(|| TestCaseError::fail("大きさ"))?;
        let found = if missing { Status::PropertyNotFound } else { Status::Ok };
        prop_assert_eq!(property_size(world.state(), (image, id, out)), Ok(status(found)));
        prop_assert_eq!(property_item(world.state(), (image, id, Number(size), out)), Ok(status(found)));
        if !missing {
            prop_assert_eq!(world.told(4), u32::try_from(value.len()).ok());
        }
    }
}
