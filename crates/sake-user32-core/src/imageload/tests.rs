use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::args::{Wide, Extent, Flags, Hinstance, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{ImageAsk, ImageReply, Imaging, LoadImage, Next};
use crate::bitmapload::{BitmapAsk, BitmapReply, LR_LOADMAP3DCOLORS, LR_LOADTRANSPARENT, Next as BitmapNext, Wish};
use crate::color::SYSTEM_COLORS;
use crate::cursors::Cursors;
use crate::iconload::{Loaded, Loading, Tables};
use crate::testing::guest_of;

/// 資源の中身の番地。
const AT: u32 = 0x2000;

const TABLES: Tables = Tables { icons: &[(1, Loaded::Shared)], cursors: &[] };

/// 色表が (0, 0, 0)・(128, 128, 128)・(192, 192, 192)・(223, 223, 223) で、画素がすべて番号 `first` の 4x1 の 8 ビットの DIB。
fn dib(first: u8) -> BTreeMap<u32, u8> {
    let words = [40_u32, 4, 1, 0x0008_0001, 0, 0, 0, 0, 4, 0, 0, 0x0080_8080, 0x00C0_C0C0, 0x00DF_DFDF];
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend([first; 4]);
    (AT..).zip(bytes).collect()
}

/// 系の色 `index` の (赤, 緑, 青)。
fn system(index: usize) -> (u8, u8, u8) {
    let [red, green, blue, _] = SYSTEM_COLORS.get(index).copied().unwrap_or_default().to_le_bytes();
    (red, green, blue)
}

proptest! {
    /// 色の置き換えの旗は、最初の画素の番号の色表の項目か灰色の項目を系の色にする。
    #[test]
    fn the_flags_replace_color_table_entries(first in 0_u8..4, transparent in any::<bool>(), map in any::<bool>()) {
        let (mut cursors, mut memory) = (Cursors::default(), dib(first));
        let flags = if transparent { LR_LOADTRANSPARENT } else { 0 } | if map { LR_LOADMAP3DCOLORS } else { 0 };
        let view = Imaging { loading: Loading { cursors: &mut cursors, tables: TABLES, guest: guest_of(&mut memory) }, long_mode: false };
        let next = Next::Bitmap(BitmapNext::Read(Wish { flags, width: 4, height: 0, long_mode: false }));
        let step = LoadImage::<Wide>::resume(view, next, ImageReply::Bitmap(BitmapReply::Found(Some(AT))));
        let Ok(Step::Ask(ImageAsk::Bitmap(BitmapAsk::Make { pixels, .. }), _)) = step else { return Err(TestCaseError::fail("作らない")) };
        let original = [(0, 0, 0), (128, 128, 128), (192, 192, 192), (223, 223, 223)];
        let expected = match (transparent, map, first) {
            (true, false, _) => system(5),
            (true, true, _) | (false, true, 2) => system(15),
            (false, true, 1) => system(16),
            (false, true, 3) => system(22),
            _ => original.get(usize::from(first)).copied().unwrap_or_default(),
        };
        prop_assert!(pixels.colors.iter().all(|color| (color.red, color.green, color.blue) == expected));
    }

    /// 資源と違う大きさと、ほかの旗は扱わない。
    #[test]
    fn other_sizes_and_flags_are_refused(width in 1_i32..8, flags in any::<u32>()) {
        let (mut cursors, mut memory) = (Cursors::default(), dib(0));
        let view = Imaging { loading: Loading { cursors: &mut cursors, tables: TABLES, guest: guest_of(&mut memory) }, long_mode: false };
        let next = Next::Bitmap(BitmapNext::Read(Wish { flags: 0, width: width.cast_unsigned(), height: 0, long_mode: false }));
        let step = LoadImage::<Wide>::resume(view, next, ImageReply::Bitmap(BitmapReply::Found(Some(AT))));
        prop_assert_eq!(matches!(step, Err(Halt::Refused(_))), width != 4);
        let view = Imaging { loading: Loading { cursors: &mut cursors, tables: TABLES, guest: guest_of(&mut memory) }, long_mode: false };
        let other = flags & !(LR_LOADTRANSPARENT | LR_LOADMAP3DCOLORS | 0x0010) != 0;
        let args = (Hinstance(0x0040_0000), Va::new(1), ValueType(0), Extent(0), Extent(0), Flags(flags & !0x0010));
        let started = LoadImage::<Wide>::start(view, args);
        prop_assert_eq!(matches!(started, Err(Halt::Refused(_))), other);
    }

    /// 上から下の DIB は NULL。x64 のプロセスだけは ERROR_INVALID_PARAMETER にする。
    #[test]
    fn a_top_down_dib_fails(long_mode in any::<bool>()) {
        let (mut cursors, mut memory) = (Cursors::default(), dib(0));
        memory.extend((AT + 8..).zip((-1_i32).to_le_bytes()));
        let view = Imaging { loading: Loading { cursors: &mut cursors, tables: TABLES, guest: guest_of(&mut memory) }, long_mode };
        let next = Next::Bitmap(BitmapNext::Read(Wish { flags: 0, width: 0, height: 0, long_mode }));
        let step = LoadImage::<Wide>::resume(view, next, ImageReply::Bitmap(BitmapReply::Found(Some(AT))));
        let Ok(Step::Done(answer)) = step else { return Err(TestCaseError::fail("尋ねた")) };
        prop_assert_eq!((answer.value, answer.error), (0, long_mode.then_some(WinError::INVALID_PARAMETER)));
    }
}
