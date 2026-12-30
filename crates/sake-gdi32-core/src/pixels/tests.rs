use proptest::prelude::*;
use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_raster::gdi::map::Bits;
use sake_winapi::args::{Color, Coord, Hdc};
use sake_winapi::guest::Guest;

use super::{CLR_INVALID, Pixelwise, get_pixel, set_pixel, set_pixel_v};
use crate::canvas::fake::Fake;
use crate::dc::Hgdi;

const DC: u32 = 0x40;
const SIDE: u32 = 8;

fn fake() -> Fake {
    let mut fake = Fake::default();
    fake.memory_dc((Hgdi(DC), Hgdi(0x41)), SIDE);
    fake
}

fn lent<'a>(table: &'a mut Fake, memory: &'a mut BTreeMap<u32, u8>) -> Pixelwise<'a> {
    let process = ProcessId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    Pixelwise { table, guest: Guest::new(memory, process), bits: Bits::Narrow }
}

proptest! {
    #[test]
    fn written_pixels_are_read_back_and_outside_ones_are_invalid(x in -20_i32..20, y in -20_i32..20, rgb in 0_u32..=0x00FF_FFFF) {
        let (mut fake, mut memory) = (fake(), BTreeMap::new());
        let inside = (0..8).contains(&x) && (0..8).contains(&y);
        let expected = if inside { rgb } else { CLR_INVALID };
        let written = set_pixel(lent(&mut fake, &mut memory), (Hdc(DC), Coord(x), Coord(y), Color(rgb))).map(|answer| answer.value);
        prop_assert_eq!(written.ok(), Some(expected));
        let read = get_pixel(lent(&mut fake, &mut memory), (Hdc(DC), Coord(x), Coord(y))).map(|answer| answer.value);
        prop_assert_eq!(read.ok(), Some(expected));
        let done = set_pixel_v(lent(&mut fake, &mut memory), (Hdc(DC), Coord(x), Coord(y), Color(rgb))).map(|answer| answer.value);
        prop_assert_eq!(done.ok(), Some(u32::from(inside)));
    }
}

#[test]
fn set_pixel_v_fails_on_a_null_dc() {
    let (mut fake, mut memory) = (fake(), BTreeMap::new());
    let done = set_pixel_v(lent(&mut fake, &mut memory), (Hdc(0), Coord(0), Coord(0), Color(0)));
    assert!(done.is_ok_and(|answer| answer.value == 0));
}
