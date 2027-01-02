use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hinstance, Ansi, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::{BitmapAsk, BitmapReply, LoadBitmap, Loading, Next, Wish};
use crate::testing::guest_of;

/// 資源の中身の番地。
const AT: u32 = 0x2000;

/// 画素の数。
fn area(width: i32, height: i32) -> usize {
    sake_num::host_len(width.unsigned_abs().saturating_mul(height.unsigned_abs()))
}

/// 32 ビットの詰めた DIB。
fn dib(width: i32, height: i32, fill: u8) -> BTreeMap<u32, u8> {
    let words = [40_u32, width.cast_unsigned(), height.cast_unsigned(), 0x0020_0001, 0, 0, 0, 0, 0, 0];
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend(vec![fill; area(width, height).saturating_mul(4)]);
    bytes.resize(bytes.len().max(52), 0);
    (AT..).zip(bytes).collect()
}

fn loading(memory: &mut BTreeMap<u32, u8>) -> Loading<'_> {
    Loading { guest: guest_of(memory), image_base: 0x0040_0000 }
}

proptest! {
    /// 下から上の DIB は画素を読んで作る頼みになり、上から下の DIB は NULL、無い資源は NULL と
    /// ERROR_RESOURCE_NAME_NOT_FOUND。
    #[test]
    fn the_found_resource_decides_the_bitmap(width in 1_i32..6, height in 1_i32..6, fill in any::<u8>(), top_down in any::<bool>()) {
        let mut memory = dib(width, if top_down { height.saturating_neg() } else { height }, fill);
        let found = LoadBitmap::<Ansi>::resume(loading(&mut memory), Next::Read(Wish::default()), BitmapReply::Found(Some(AT)));
        match found {
            Ok(Step::Done(answer)) => prop_assert!(top_down && answer.value == 0 && answer.error.is_none()),
            Ok(Step::Ask(BitmapAsk::Make { width: wide, height: tall, pixels }, Next::Return)) => {
                prop_assert!(!top_down);
                prop_assert_eq!((wide, tall), (width.unsigned_abs(), height.unsigned_abs()));
                prop_assert_eq!(pixels.colors.len(), area(width, height));
                prop_assert!(pixels.colors.iter().all(|color| (color.red, color.green, color.blue) == (fill, fill, fill)));
            }
            _ => return Err(TestCaseError::fail("思わぬ歩み")),
        }
        let missing = LoadBitmap::<Ansi>::resume(loading(&mut memory), Next::Read(Wish::default()), BitmapReply::Found(None));
        let Ok(Step::Done(answer)) = missing else { return Err(TestCaseError::fail("尋ねた")) };
        prop_assert_eq!((answer.value, answer.error), (0, Some(WinError::RESOURCE_NAME_NOT_FOUND)));
    }

    /// NULL のモジュールは名前を読まずに系のビットマップを頼み、番号の名前はその番号で資源を引く。
    #[test]
    fn a_null_module_asks_for_the_system_bitmap(id in 1_u32..0x1_0000, module in 1_u32..) {
        let mut memory = BTreeMap::new();
        let system = LoadBitmap::<Wide>::start(loading(&mut memory), (Hinstance(0), Va::new(id)));
        prop_assert!(matches!(system, Ok(Step::Ask(BitmapAsk::System(name), Next::Return)) if name == id));
        let resource = LoadBitmap::<Wide>::start(loading(&mut memory), (Hinstance(module), Va::new(id)));
        let Ok(Step::Ask(BitmapAsk::Find { module: asked, key }, Next::Read(_))) = resource else { return Err(TestCaseError::fail("引かない")) };
        prop_assert_eq!((asked, key), (module, sake_pe::Key::Id(u16::try_from(id).map_err(|_| TestCaseError::fail("番号"))?)));
    }
}
