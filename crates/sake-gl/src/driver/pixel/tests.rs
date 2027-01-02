use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, DataLength, GlInt, Index, Number};
use sake_winapi::guest::Guest;

use super::{
    Borrowed, ChooseFormat, CreateLayerContext, DescribeFormat, DescribeLayerPlane, GdiGetFormat, GdiSetFormat, GetFormat, LayerPaletteEntries, RealizeLayerPalette, SetFormat,
};
use crate::driver::Driver;
use crate::driver::calls::{OnAim, Wgl};
use crate::driver::tests::{thread, window};
use crate::surface::{Target, WindowHandle};

/// `T` の関数を、ウィンドウの DC で呼んだ答えの値。
fn call<T: OnAim>(driver: &mut Driver, memory: &mut BTreeMap<u32, u8>, loaded: bool, args: T::Args) -> u32 {
    let (_, kept) = T::split(args);
    let mut state = Wgl { driver, thread: thread(1), exact: false, loaded, guest: Guest::sole(memory) };
    T::answer(&mut state, window(sake_geom::Size { width: 4, height: 4 }), kept).unwrap().value
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 選んだ形式が読み戻せ、並びの書き出した形式を選び直せる。重ねの面は無い。
    #[test]
    fn a_chosen_format_is_read_back(index in 1_u32..5) {
        let (mut driver, mut memory) = (Driver::default(), (0x100..0x200).map(|at| (at, 0)).collect::<BTreeMap<u32, u8>>());
        let (dc, at) = (Hgdi(7), Va::new(0x100));
        prop_assert_eq!(call::<SetFormat>(&mut driver, &mut memory, true, (dc, Index(index), Va::new(0))), 1);
        prop_assert_eq!(call::<GetFormat>(&mut driver, &mut memory, true, (dc,)), index);
        prop_assert!(call::<DescribeFormat>(&mut driver, &mut memory, true, (dc, Index(index), DataLength(40), at)) > 0);
        prop_assert!(call::<ChooseFormat>(&mut driver, &mut memory, true, (dc, at)) > 0);
        prop_assert!(call::<CreateLayerContext>(&mut driver, &mut memory, true, (dc, GlInt(0))) != 0);
        prop_assert_eq!(call::<CreateLayerContext>(&mut driver, &mut memory, true, (dc, GlInt(1))), 0);
        prop_assert_eq!(call::<DescribeLayerPlane>(&mut driver, &mut memory, true, (dc, Index(index), GlInt(1), DataLength(0), at)), 0);
        prop_assert_eq!(call::<LayerPaletteEntries>(&mut driver, &mut memory, true, (dc, GlInt(1), Index(0), Number(0), at)), 0);
        prop_assert_eq!(call::<RealizeLayerPalette>(&mut driver, &mut memory, true, (dc, GlInt(1), Bool32(0))), 0);
    }

    /// gdi32 の関数は、opengl32 が載っていなければ、呼び出しの後に選んだ形式を捨て、SetPixelFormat を呼んだことは残す。
    #[test]
    fn a_borrowed_call_forgets_unless_loaded(index in 1_u32..5, loaded in any::<bool>()) {
        let (mut driver, mut memory) = (Driver::default(), BTreeMap::new());
        let target = Target::Window(WindowHandle(1));
        prop_assert_eq!(call::<Borrowed<GdiSetFormat>>(&mut driver, &mut memory, loaded, (Hgdi(7), Index(index), Va::new(0))), 1);
        prop_assert_eq!(driver.chosen(target).is_some(), loaded);
        prop_assert!(driver.asked);
        prop_assert_eq!(call::<GdiGetFormat>(&mut driver, &mut memory, true, (Hgdi(7),)), if loaded { index } else { 0 });
    }
}
