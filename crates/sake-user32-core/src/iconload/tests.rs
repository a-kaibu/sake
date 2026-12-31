use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_pe::Key;
use sake_winapi::args::{Extent, Flags, Hinstance, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Icons, Images, ImageAsked, Kind, Load, Loaded, Loading, Next, ResourceAsk, ResourceReply, Tables, Wanted, dib_shape, is_shared_small_icon};
use crate::cursors::{Cursors, Hcursor, IconSize};
use crate::testing::guest_of;
use sake_gdi32_core::surface::Depth;
use sake_geom::{Point, Size};

const TABLES: Tables = Tables { icons: &[(1, Loaded::Shared), (2, Loaded::Null), (3, Loaded::Shared)], cursors: &[(1, Loaded::Missing(WinError::INVALID_HANDLE)), (5, Loaded::Shared)] };

fn loading<'a>(cursors: &'a mut Cursors, memory: &'a mut BTreeMap<u32, u8>) -> Loading<'a> {
    Loading { cursors, tables: TABLES, guest: guest_of(memory) }
}

#[test]
fn shared_handles_are_numbered_in_order() {
    let handles: Vec<Option<Hcursor>> = [(Kind::Icon, 1), (Kind::Icon, 2), (Kind::Icon, 3), (Kind::Cursor, 1), (Kind::Cursor, 5)].into_iter().map(|(kind, id)| TABLES.handle_of(kind, id)).collect();
    assert_eq!(handles, [Some(Hcursor(0x0001_0005)), None, Some(Hcursor(0x0001_0007)), None, Some(Hcursor(0x0001_0009))]);
    assert!(TABLES.shared().icons.contains(Hcursor(0x0001_0007)));
    assert!(TABLES.shared().cursors.contains(Hcursor(0x0001_0009)));
}

proptest! {
    /// 白黒の 32x32 の DIB は熱点を保った形になり、短い DIB は扱わない。
    #[test]
    fn a_cursor_image_keeps_its_hot_spot(x in any::<u16>(), y in any::<u16>(), fill in any::<u8>()) {
        let words = [40_u32, 32, 64, 0x0001_0001, 0, 0, 0, 0, 0, 0, 0, 0x00FF_FFFF];
        let mut dib: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let short = dib_shape(Point { x, y }, &dib, Depth::Indexed8).is_err();
        prop_assert!(short);
        dib.extend([fill; 256]);
        let cursor = dib_shape(Point { x, y }, &dib, Depth::Indexed8).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        prop_assert_eq!(cursor.hot, (i32::from(x), i32::from(y)));
    }

    /// 種類と大きさと旗がどれも測った形のときだけ、共有の小さいアイコン。
    #[test]
    fn only_the_shared_small_icon_is_measured(kind in 0_u32..3, width in 15_u32..18, height in 15_u32..18, flags in prop_oneof![Just(0x8000_u32), Just(0x8010_u32), any::<u32>()]) {
        let expected = (kind, width, height, flags) == (1, 16, 16, 0x8000);
        prop_assert_eq!(is_shared_small_icon(ImageAsked { kind, size: Size { width, height }, flags }), expected);
    }

    /// NULL のモジュールは番号の表で答え、表に無い番号は扱わない。
    #[test]
    fn a_null_module_answers_from_the_table(id in 0_u32..8) {
        let (mut cursors, mut memory) = (Cursors::default(), BTreeMap::new());
        let step = Load::<Icons<false>>::start(loading(&mut cursors, &mut memory), (Hinstance(0), Va::new(id)));
        match TABLES.icons.iter().find(|(known, _)| *known == id) {
            Some((_, Loaded::Shared)) => {
                let Ok(Step::Done(answer)) = step else { return Err(TestCaseError::fail("尋ねた")) };
                prop_assert_eq!(Some(Hcursor(answer.value)), TABLES.handle_of(Kind::Icon, id));
            }
            Some(_) => {
                let answered_null = matches!(&step, Ok(Step::Done(answer)) if answer.value == 0);
                prop_assert!(answered_null);
            }
            None => prop_assert!(matches!(step, Err(Halt::Refused(_)))),
        }
    }

    /// 資源のディレクトリの無いモジュールはどの LoadImage でも ERROR_RESOURCE_DATA_NOT_FOUND。
    #[test]
    fn a_module_without_resources_fails_before_the_name(module in 1_u32.., width in 15_i32..18, flags in prop_oneof![Just(0x8000_u32), Just(0_u32)]) {
        let (mut cursors, mut memory) = (Cursors::default(), BTreeMap::new());
        let args = (Hinstance(module), Va::new(1), ValueType(1), Extent(width), Extent(16), Flags(flags));
        let started = Load::<Images<false>>::start(loading(&mut cursors, &mut memory), args);
        let Ok(Step::Ask(ResourceAsk::Directory { module: asked }, next)) = started else { return Err(TestCaseError::fail("尋ねない")) };
        prop_assert_eq!(asked, module);
        let shared = width == 16 && flags == 0x8000;
        let wanted = if shared { Wanted::Icon { size: IconSize::Small } } else { Wanted::Unmeasured };
        prop_assert_eq!(&next, &Next::Directory { module, name: 1, wanted });
        let answered = Load::<Images<false>>::resume(loading(&mut cursors, &mut memory), next, ResourceReply::Present(false));
        let Ok(Step::Done(answer)) = answered else { return Err(TestCaseError::fail("尋ねた")) };
        prop_assert_eq!((answer.value, answer.error), (0, Some(WinError::RESOURCE_DATA_NOT_FOUND)));
    }

    /// 同じ名前のアイコンの組は二度目から覚えたハンドルを返し、無い組は NULL。
    #[test]
    fn an_icon_group_is_shared_by_name(module in 1_u32.., id in 1_u16..) {
        let (mut cursors, mut memory) = (Cursors::default(), BTreeMap::new());
        let next = Next::Directory { module, name: u32::from(id), wanted: Wanted::Icon { size: IconSize::Default } };
        let asked = Load::<Icons<false>>::resume(loading(&mut cursors, &mut memory), next.clone(), ResourceReply::Present(true));
        let Ok(Step::Ask(ResourceAsk::Exists { key, .. }, found)) = asked else { return Err(TestCaseError::fail("尋ねない")) };
        prop_assert_eq!(&key, &Key::Id(id));
        let missing = Load::<Icons<false>>::resume(loading(&mut cursors, &mut memory), found.clone(), ResourceReply::Present(false));
        let Ok(Step::Done(answer)) = missing else { return Err(TestCaseError::fail("尋ねた")) };
        prop_assert_eq!((answer.value, answer.error), (0, Some(WinError::RESOURCE_TYPE_NOT_FOUND)));
        let made = Load::<Icons<false>>::resume(loading(&mut cursors, &mut memory), found, ResourceReply::Present(true));
        let Ok(Step::Done(first)) = made else { return Err(TestCaseError::fail("作らない")) };
        let again = Load::<Icons<false>>::resume(loading(&mut cursors, &mut memory), next, ResourceReply::Present(true));
        let Ok(Step::Done(second)) = again else { return Err(TestCaseError::fail("尋ねた")) };
        prop_assert_eq!(first.value, second.value);
    }
}
