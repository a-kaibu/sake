use proptest::prelude::*;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, GpFont, GpFormat, GpGraphics};
use sake_winapi::guest::Va;

use super::calls::{State, measure_character_ranges, measure_string};
use crate::objects::answer;
use crate::paint::tests::World;

/// フォントも並べ方も無い世界で `call` を呼ぶ。
fn run<T>(call: impl FnOnce(State<'_>) -> T) -> T {
    let mut world = World::new(0);
    let (fonts, formats, mut families, mut hint, mut regions) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), None, BTreeMap::new());
    call(State { paint: world.state(), fonts: &fonts, formats: &formats, families: &mut families, system_hint: &mut hint, regions: &mut regions })
}

proptest! {
    #[test]
    fn a_null_pointer_is_an_invalid_parameter(which in 0usize..3, address in 1u32..0x100) {
        let mut pointers = [address; 3];
        pointers[which] = 0;
        let [out, text, rect] = pointers.map(Va::new);
        let none = Va::new(0);
        let measured = run(|state| measure_string(state, (GpGraphics(1), text, DataLength(0), GpFont(1), rect, GpFormat(0), out, none, none)));
        prop_assert_eq!(measured, Ok(answer(Status::InvalidParameter)));
        let ranged = run(|state| measure_character_ranges(state, (GpGraphics(1), text, DataLength(0), GpFont(1), rect, GpFormat(1), DataLength(0), out)));
        prop_assert_eq!(ranged, Ok(answer(Status::InvalidParameter)));
    }

    #[test]
    fn ranges_need_a_format_and_a_font(address in 1u32..0x100) {
        let at = Va::new(address);
        let ranged = run(|state| measure_character_ranges(state, (GpGraphics(1), at, DataLength(0), GpFont(1), at, GpFormat(0), DataLength(0), at)));
        prop_assert_eq!(ranged, Ok(answer(Status::InvalidParameter)));
        let measured = run(|state| measure_string(state, (GpGraphics(1), at, DataLength(0), GpFont(0), at, GpFormat(0), at, at, at)));
        prop_assert_eq!(measured, Ok(answer(Status::InvalidParameter)));
    }
}
