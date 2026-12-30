//! 色のキーと色表の問い合わせの性質。

use proptest::prelude::*;

use super::*;
use crate::borrow::bench::{DATA, KEY, OUT, THIS, memory, poke, run, surface, table, word};
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object};
use crate::planes::{Owner, Palette};

/// 8 ビット (DDPCAPS_8BIT) の色表。項目 n は n の 4 バイト。
fn palette() -> Palette {
    let colors = (0..256_u32).map(u32::to_le_bytes).collect();
    Palette { owner: Owner::borrowed(0), caps: 0x4, entries: Entries::Colors(colors) }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn ddraw_entries_come_from_the_range(flags in prop_oneof![Just(0_u32), any::<u32>()], first in 0..300_u32, count in 0..32_u32) {
        let (mut table, mut memory) = (table(Kind::Palette(palette())), memory());
        let got = run(&mut table, &mut memory, |s| get_entries(s, (THIS, Flags(flags), Index(first), DataLength(count), OUT))).unwrap();
        let inside = flags == 0 && count > 0 && first.saturating_add(count) <= 256;
        let range = entry_range(&mut table, (THIS, Flags(flags), Index(first), DataLength(count))).unwrap();
        prop_assert_eq!(range.map(|range| range.len()), inside.then(|| usize::try_from(count).unwrap()));
        prop_assert_eq!(got.value, if inside { DD_OK } else { DDERR_INVALIDPARAMS });
        if inside {
            prop_assert_eq!(word(&mut memory, OUT), first);
        }
        run(&mut table, &mut memory, |s| get_caps(s, (THIS, DATA))).unwrap();
        prop_assert_eq!(word(&mut memory, DATA), 0x4);
        let again = run(&mut table, &mut memory, |s| initialize_palette(s, (THIS, THIS, Flags(0), KEY))).unwrap();
        prop_assert_eq!(again.value, DDERR_ALREADYINITIALIZED);
    }

    #[test]
    fn ddraw_palettes_answer_their_interface(bogus in any::<[u8; 16]>()) {
        let (mut table, mut memory) = (table(Kind::Palette(palette())), memory());
        poke(&mut memory, KEY, &IID_PALETTE);
        let own = run(&mut table, &mut memory, |s| query_interface_palette(s, (THIS, KEY, OUT))).unwrap();
        prop_assert_eq!((own.value, word(&mut memory, OUT)), (DD_OK, THIS.0));
        prop_assume!(bogus != IID_PALETTE && bogus != IID_IUNKNOWN);
        poke(&mut memory, KEY, &bogus);
        let other = run(&mut table, &mut memory, |s| query_interface_palette(s, (THIS, KEY, OUT))).unwrap();
        prop_assert_eq!(other.value, E_FAIL);
    }

    #[test]
    fn ddraw_surface_keys_and_palettes_come_back(key in proptest::option::of(any::<u32>()), flags in prop_oneof![0..32_u32, any::<u32>()]) {
        let mut held = surface(0, SurfaceVersion::Seventh);
        held.key = key;
        held.palette = Some(0x41);
        let (mut table, mut memory) = (table(Kind::Surface(Box::new(held))), memory());
        table.objects.insert(0x41, Object { refs: 1, kind: Kind::Palette(palette()), serial: 1 });
        run(&mut table, &mut memory, |s| get_palette(s, (THIS, DATA))).unwrap();
        prop_assert_eq!(word(&mut memory, DATA), 0x41);
        let got = run(&mut table, &mut memory, |s| get_color_key(s, (THIS, Flags(flags), OUT))).unwrap();
        let expected = match (flags, key) {
            (DDCKEY_SRCBLT, Some(_)) => DD_OK,
            (DDCKEY_SRCBLT | DDCKEY_DESTBLT | DDCKEY_DESTOVERLAY, _) => DDERR_NOCOLORKEY,
            _ => DDERR_INVALIDPARAMS,
        };
        prop_assert_eq!(got.value, expected);
        if expected == DD_OK {
            prop_assert_eq!(Some(word(&mut memory, OUT)), key);
        }
        prop_assert_eq!(key_flags(flags).is_none(), flags == DDCKEY_SRCBLT || flags == DDCKEY_SRCBLT | DDCKEY_COLORSPACE);
    }

    #[test]
    fn ddraw_a_set_color_key_keeps_the_low_value(low in any::<u32>(), high in any::<u32>()) {
        let mut surface = surface(0, SurfaceVersion::Seventh);
        surface.backing = Some(crate::planes::Backing { pixels: 0x1000, reserved: 0x1000 });
        let (mut table, mut memory) = (table(Kind::Surface(Box::new(surface))), memory());
        poke(&mut memory, KEY, &ColorKey { low, high }.bytes());
        let got = run(&mut table, &mut memory, |s| set_color_key(s, (THIS, Flags(DDCKEY_SRCBLT), KEY))).unwrap();
        prop_assert_eq!(got.value, DD_OK);
        prop_assert_eq!(table.surface(THIS.0).unwrap().key, Some(low));
        let got = run(&mut table, &mut memory, |s| set_color_key(s, (THIS, Flags(DDCKEY_SRCBLT | DDCKEY_COLORSPACE), KEY))).unwrap();
        prop_assert_eq!(got.value, if low == high { DD_OK } else { DDERR_NOCOLORKEYHW });
    }
}
