//! ビューポートとオーバーレイとガンマの問い合わせの性質。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Coord, DataLength, Flags, Number, Param};
use sake_winapi::guest::Va;

use super::*;
use crate::borrow::bench::{DATA, KEY, OUT, SIZE as SIZE_AT, THIS, memory, poke, run, surface, table, word};
use crate::codes::{DDERR_ALREADYINITIALIZED, DDERR_NOTAOVERLAYSURFACE, E_NOTIMPL};
use crate::creation::{DDSCAPS_PRIMARYSURFACE, DDSCAPS_VIDEOMEMORY};
use crate::faces::SurfaceVersion;
use crate::gamma::calls::get_gamma_ramp;
use crate::objects::{Object, Table};
use crate::planes::Owner;
use crate::surface::overlay;

/// 番地 [`THIS`] にビューポートだけを持つ表。
fn viewports(window: Option<Window>, lights: Vec<u32>, background: Option<u32>) -> Table {
    table(Kind::Viewport(Box::new(Viewport { owner: Owner::borrowed(0), device: None, window, background, lights, depth: None })))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn ddraw_background_depth_and_eviction_answer(face in proptest::option::of(1_u32..0x100)) {
        let mut held = viewports(None, Vec::new(), None);
        held.viewport_mut(THIS.0).unwrap().depth = face.map(|face| crate::scene::Backdrop { face });
        let mut memory = memory();
        let answer = run(&mut held, &mut memory, |s| crate::scene::backdrop::get_background_depth(s, (THIS, OUT, DATA))).unwrap();
        prop_assert_eq!(answer.value, DD_OK);
        prop_assert_eq!((word(&mut memory, OUT), word(&mut memory, DATA)), (face.unwrap_or_default(), u32::from(face.is_some())));
        prop_assert!(run(&mut held, &mut memory, |s| crate::legacy::calls::evict_managed_textures(s, (THIS,))).is_err());
    }

    #[test]
    fn ddraw_viewport_queries_follow_the_state(background in proptest::option::of(0x41..0x50_u32), scaled in any::<bool>()) {
        let (mut held, mut memory) = (viewports(None, Vec::new(), background), memory());
        poke(&mut memory, DATA, &44_u32.to_le_bytes());
        let read = run(&mut held, &mut memory, |s| if scaled { get_viewport(s, (THIS, DATA)) } else { get_viewport2(s, (THIS, DATA)) }).unwrap();
        prop_assert_eq!(read.value, D3DERR_VIEWPORTDATANOTSET);
        let written = run(&mut held, &mut memory, |s| if scaled { set_viewport(s, (THIS, DATA)) } else { set_viewport2(s, (THIS, DATA)) }).unwrap();
        prop_assert_eq!(written.value, D3DERR_VIEWPORTHASNODEVICE);
        run(&mut held, &mut memory, |s| get_background(s, (THIS, OUT, KEY))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), background.unwrap_or(0));
        prop_assert_eq!(word(&mut memory, KEY), u32::from(background.is_some()));
        prop_assert_eq!(run(&mut held, &mut memory, |s| set_background(s, (THIS, Number(0)))).unwrap().value, E_INVALIDARG);
        prop_assert_eq!(run(&mut held, &mut memory, |s| set_background(s, (THIS, Number(0x99)))).unwrap().value, DD_OK);
        prop_assert_eq!(held.viewport(THIS.0).unwrap().background, background);
        prop_assert!(held.viewport_mut(THIS.0).is_ok());
    }

    #[test]
    fn ddraw_viewport_lights_walk(flag in 0..4_u32) {
        let (mut held, mut memory) = (viewports(None, vec![0x41], None), memory());
        held.objects.insert(0x41, Object { refs: 1, kind: Kind::Light(crate::scene::Light { owner: Owner::borrowed(0), words: Vec::new(), viewport: None }), serial: 1 });
        let found = run(&mut held, &mut memory, |s| next_light(s, (THIS, ComObject(0), OUT, Number(flag)))).unwrap();
        prop_assert!(found.value == DD_OK || found.value == E_INVALIDARG);
        prop_assert!(run(&mut held, &mut memory, |s| next_viewport(s, (THIS, ComObject(0), OUT, Number(flag)))).is_err());
        prop_assert!(run(&mut held, &mut memory, |s| get_current_viewport(s, (THIS, OUT))).is_err());
        poke(&mut memory, KEY, &[0; 16]);
        let other = run(&mut held, &mut memory, |s| query_interface_part(s, (THIS, KEY, DATA))).unwrap();
        prop_assert_eq!((other.value, word(&mut memory, DATA)), (E_NOINTERFACE, 0));
    }

    #[test]
    fn ddraw_overlay_methods_answer(video in any::<bool>(), flags in 0..6_u32, pointer in 0..2_u32) {
        let caps = if video { DDSCAPS_VIDEOMEMORY } else { 0 };
        let (mut held, mut memory) = (table(Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh)))), memory());
        let at = Va::new(pointer.wrapping_mul(DATA.get()));
        let none = ComObject(0);
        let answers = [
            run(&mut held, &mut memory, |s| overlay::initialize_surface(s, (THIS, none, at))).unwrap().value,
            run(&mut held, &mut memory, |s| overlay::blt_batch(s, (THIS, at, DataLength(0), Flags(flags)))).unwrap().value,
            run(&mut held, &mut memory, |s| overlay::add_overlay_dirty_rect(s, (THIS, at))).unwrap().value,
            run(&mut held, &mut memory, |s| overlay::set_overlay_position(s, (THIS, Coord(0), Coord(0)))).unwrap().value,
            run(&mut held, &mut memory, |s| overlay::update_overlay_z_order(s, (THIS, Flags(flags), none))).unwrap().value,
        ];
        prop_assert_eq!(answers, [DDERR_ALREADYINITIALIZED, E_NOTIMPL, E_INVALIDARG, DDERR_NOTAOVERLAYSURFACE, DDERR_NOTAOVERLAYSURFACE]);
        let replaced = run(&mut held, &mut memory, |s| overlay::set_surface_desc(s, (THIS, at, Flags(0))));
        prop_assert_eq!(replaced.is_err(), pointer != 0);
        let ordered = run(&mut held, &mut memory, |s| overlay::enum_overlay_z_orders(s, (THIS, Flags(flags), Param(0), at))).unwrap().value;
        prop_assert_eq!(ordered == DD_OK, pointer != 0 && flags <= 3);
        let updated = run(&mut held, &mut memory, |s| overlay::update_overlay(s, (THIS, ComObject(pointer), ComObject(pointer), none, Flags(flags), at)));
        prop_assert_eq!(updated.is_err(), pointer != 0);
        let shown = run(&mut held, &mut memory, |s| overlay::update_overlay_display(s, (THIS, Flags(flags)))).unwrap().value;
        prop_assert_eq!(shown, if flags != 0 { E_INVALIDARG } else if video { DD_OK } else { E_NOTIMPL });
        poke(&mut memory, DATA, &[0xff; 8]);
        let position = run(&mut held, &mut memory, |s| overlay::get_overlay_position(s, (THIS, DATA, Va::new(DATA.get().wrapping_add(4))))).unwrap();
        prop_assert_eq!((position.value, word(&mut memory, DATA)), (DDERR_NOTAOVERLAYSURFACE, 0));
    }

    #[test]
    fn ddraw_gamma_ramps_belong_to_primaries(primary in any::<bool>(), flags in 0..2_u32) {
        let caps = if primary { DDSCAPS_PRIMARYSURFACE } else { 0 };
        let (mut held, mut memory) = (table(Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh)))), memory());
        prop_assert_eq!(held.gamma_adjustable(THIS, Flags(flags)).unwrap(), primary && flags == 0);
        let absent = run(&mut held, &mut memory, |s| get_gamma_ramp(s, (THIS, Flags(flags), Va::new(0)))).unwrap();
        prop_assert_eq!(absent.value, E_INVALIDARG);
        if !(primary && flags == 0) {
            prop_assert_eq!(run(&mut held, &mut memory, |s| get_gamma_ramp(s, (THIS, Flags(flags), SIZE_AT))).unwrap().value, E_INVALIDARG);
        }
    }
}
