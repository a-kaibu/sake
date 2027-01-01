use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};

use super::calls::{get_handle, get_height, get_type, get_width};
use super::{Gallery, Picture, Pictures, himetric};

/// 出力先。
const OUT: Va = Va::new(0x100);

proptest! {
    #[test]
    fn himetric_rounds_like_mul_div(pixels in 0_u32..100_000) {
        let exact = u64::from(pixels).saturating_mul(2540);
        prop_assert_eq!(u64::try_from(himetric(pixels).unwrap()).unwrap(), exact.saturating_add(48) / 96);
    }

    #[test]
    fn a_picture_lives_until_its_release(bitmap in any::<u32>(), width in 1_u32..500, height in 1_u32..500) {
        let mut pictures = Pictures::default();
        let picture = Picture { bitmap: Hgdi(bitmap), pixels: (width, height), himetric: (himetric(width).unwrap(), himetric(height).unwrap()) };
        pictures.insert(8, picture);
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0x100..0x108).map(|at| (at, 0)).collect();
        let mut read = |method: fn(Gallery<'_>, (ComObject, Va)) -> Result<sake_winapi::step::Answer, sake_winapi::step::Halt>, pictures: &mut Pictures| {
            method(Gallery { guest: Guest::sole(&mut memory), pictures, word: sake_winapi::word::Word::Narrow }, (ComObject(8), OUT)).unwrap();
            u32::from_le_bytes(Guest::sole(&mut memory).read::<4>(OUT).unwrap())
        };
        prop_assert_eq!(read(get_handle, &mut pictures), bitmap);
        prop_assert_eq!(read(get_width, &mut pictures), picture.himetric.0.cast_unsigned());
        prop_assert_eq!(read(get_height, &mut pictures), picture.himetric.1.cast_unsigned());
        prop_assert_eq!(read(get_type, &mut pictures) & 0xFFFF, 1);
        prop_assert_eq!(pictures.release(8).unwrap(), Err(Hgdi(bitmap)));
        prop_assert!(pictures.picture(8).is_err());
    }
}
