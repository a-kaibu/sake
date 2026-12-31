use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::factory::components::Component;
use crate::listed::Listed;
use crate::source::Objects;
use crate::testing::word;

const FORMAT: u32 = 0x100;
const OUT: u32 = 0x200;
/// GUID_WICPixelFormat32bppBGRA。
const GUID: [u8; 16] = [0x24, 0xc3, 0xdd, 0x6f, 0x03, 0x4e, 0xfe, 0x4b, 0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x0f];

fn memory() -> BTreeMap<u32, u8> {
    (FORMAT..).zip(GUID).chain((OUT..OUT + 4).map(|at| (at, 0xcc))).collect()
}

fn lent<'a>(objects: &'a Objects, listed: &'a mut Listed, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    State { objects, listed, component: |_| Component::Unregistered, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn the_pixels_are_the_mapped_view(width in 1_u32..64, height in 1_u32..64, stride in 1_u32..1024, offset in 0_u32..0x4_0000, view in 1_u32..0x1000, access in 0_u32..4, address in 1_u32..) {
        let (objects, mut listed, mut memory) = (Objects::default(), Listed::default(), memory());
        let view = view.wrapping_mul(0x1_0000);
        let args = (Span(width), Span(height), Va::new(FORMAT), Handle(1), DataLength(stride), Offset(offset), AccessMask(access), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let started = CreateBitmapFromSectionEx::start(lent(&objects, &mut listed, &mut memory), args);
        if access != 1 {
            let invalid = matches!(started, Ok(Step::Done(Answer { value: 0x8007_0057, .. })));
            prop_assert!(invalid);
            return Ok(());
        }
        let Ok(Step::Ask(Wanted::Map { low, len, .. }, next)) = started else { panic!("置く頼みが無い") };
        prop_assert_eq!(low & 0xffff, 0);
        prop_assert_eq!(len, (offset & 0xffff).wrapping_add(stride.wrapping_mul(height)));
        let Ok(Step::Ask(Wanted::Object(object), next)) = CreateBitmapFromSectionEx::resume(lent(&objects, &mut listed, &mut memory), next, Supplied::Mapped(Ok(view))) else { panic!("作る頼みが無い") };
        let Object::Bitmap(bitmap) = *object else { panic!("ビットマップでない") };
        let held = Held { at: view.wrapping_add(offset & 0xffff), stride };
        prop_assert_eq!(bitmap.pixels, Pixels::Section { held, view });
        prop_assert_eq!(bitmap.resolution, SCREEN);
        let done = CreateBitmapFromSectionEx::resume(lent(&objects, &mut listed, &mut memory), next, Supplied::Made(address));
        let ok = matches!(done, Ok(Step::Done(Answer { value: 0, error: Some(WinError::SUCCESS), .. })));
        prop_assert!(ok);
        prop_assert_eq!(word(&memory, OUT), address);
    }
}
