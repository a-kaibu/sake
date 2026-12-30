use super::{Copied, CursorHandle, Fronted, GetFrontBuffer, Reveal, SIDE, Screen, SetCursorPosition, SetCursorProperties, ShowCursor, Source, scaled, show};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, ComObject, Coord, Flags, Pixel};
use sake_winapi::step::{Halt, Operation, Step};
use crate::common::table::Object;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d8::fixed::tests::{DEVICE, Thing};
use crate::d3d8::image::{POOL_DEFAULT, POOL_SYSTEMMEM};
use crate::d3d8::lock::tests::{Face, Own, SURFACE, own, world};
use crate::d3d8::resource::Resourcing;
use crate::d3d8::resource::tests::World;
use crate::d3d8::update::Layout;
use proptest::collection::vec;
use sake_raster::geom::Point;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_spot_inside_stays_inside(at in 0u32..4096, side in 0u32..13) {
        let side = 1u32 << side;
        let spot = scaled(at & side.wrapping_sub(1), SIDE, side);
        prop_assert!(spot.is_some_and(|spot| spot < SIDE));
    }

    #[test]
    fn only_opaque_texels_show(texels in vec(any::<u32>(), 1024)) {
        let made = Source { width: 32, height: 32, hot: Point { x: 31, y: 0 } }.picture(&texels);
        prop_assert!(made.is_some());
        if let Some(made) = made {
            prop_assert_eq!(made.hot, Point { x: 31, y: 0 });
            for (at, (texel, color)) in (0u32..).zip(texels.iter().zip(&made.colors)) {
                let solid = texel >> 24 == 0xFF;
                prop_assert_eq!(*color, if solid { *texel } else { 0 });
                let byte = made.and.get(usize::try_from(at >> 3).unwrap_or_default()).copied().unwrap_or_default();
                prop_assert_eq!(byte & (0x80 >> (at & 7)) == 0, solid);
            }
        }
        prop_assert_eq!(Source { width: 32, height: 32, hot: Point { x: 32, y: 0 } }.picture(&texels), None);
    }

    #[test]
    fn the_screen_lands_in_the_top_left(screen in vec(any::<u8>(), 16), alpha in any::<u8>()) {
        let mut pixels = vec![7u8; 48];
        show(Screen { pixels: &screen, width: 2 }, Copied { pixels: &mut pixels, pitch: 16, alpha });
        for (at, byte) in (0u32..).zip(pixels) {
            let (column, row, lane) = ((at >> 2) & 3, at >> 4, at & 3);
            let wanted = if column < 2 && row < 2 {
                let from = row.wrapping_mul(8).wrapping_add(column.wrapping_mul(4)).wrapping_add(lane);
                if lane == 3 { Some(alpha) } else { screen.get(usize::try_from(from).unwrap_or_default()).copied() }
            } else {
                Some(7)
            };
            prop_assert_eq!(Some(byte), wanted);
        }
    }
}

/// 装置の印を `cursor` にした世界。
fn device_world(pool: u32, cursor: Option<CursorHandle>) -> World<Face> {
    let mut world = world(Layout::Flat, pool);
    let mut thing = Thing::device();
    if let Thing::Device(unit) = &mut thing {
        unit.cursor = cursor;
    }
    let surface = Own { host: Some(vec![0; 256]), ..own(pool) };
    world.objects.insert(SURFACE.0, Object::new(1, None, Face::Surface(surface)));
    world.objects.insert(DEVICE.0, Object::new(1, None, Face::Device(thing)));
    world
}

/// 答えで済んだ値。頼んだなら `None`。
fn done<A, N>(step: Result<Step<A, N>, Halt>) -> Option<u32> {
    match step.expect("答えるか頼む") {
        Step::Done(answer) => Some(answer.value),
        Step::Ask(..) => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_device_without_a_cursor_leaves_the_pointer(x in any::<i32>(), y in any::<i32>(), held in any::<bool>()) {
        let mut world = device_world(POOL_SYSTEMMEM, held.then_some(CursorHandle(5)));
        let step = SetCursorPosition::<Face>::start(world.lent(), (DEVICE, Coord(x), Coord(y), Flags(0)));
        prop_assert_eq!(done(step), (!held).then_some(0));
    }

    #[test]
    fn showing_answers_whether_it_was_shown(show in any::<bool>(), was in any::<bool>()) {
        let mut world = device_world(POOL_SYSTEMMEM, Some(CursorHandle(5)));
        let Ok(Step::Ask(asked, next)) = ShowCursor::<Face>::start(world.lent(), (DEVICE, Bool32(u32::from(show)))) else {
            panic!("頼まない");
        };
        prop_assert_eq!(asked, Reveal { cursor: CursorHandle(5), show });
        prop_assert_eq!(done(ShowCursor::<Face>::resume(world.lent(), next, was)), Some(u32::from(was)));
        let mut bare = device_world(POOL_SYSTEMMEM, None);
        prop_assert_eq!(done(ShowCursor::<Face>::start(bare.lent(), (DEVICE, Bool32(1)))), Some(0));
    }

    #[test]
    fn only_a_fitting_picture_becomes_the_cursor(x in 0u32..16, y in 0u32..16, made in any::<bool>()) {
        let mut world = device_world(POOL_SYSTEMMEM, Some(CursorHandle(5)));
        prop_assert_eq!(done(SetCursorProperties::<Face>::start(world.lent(), (DEVICE, Pixel(x), Pixel(y), ComObject(0)))), Some(INVALIDCALL));
        let Ok(Step::Ask(asked, next)) = SetCursorProperties::<Face>::start(world.lent(), (DEVICE, Pixel(x), Pixel(y), SURFACE)) else {
            panic!("頼まない");
        };
        prop_assert_eq!(asked.before, Some(CursorHandle(5)));
        prop_assert_eq!(asked.picture.is_some(), x < 8 && y < 8);
        let after = made.then_some(CursorHandle(6));
        prop_assert_eq!(done(SetCursorProperties::<Face>::resume(world.lent(), next, after)), Some(if made { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(done(SetCursorPosition::<Face>::start(world.lent(), (DEVICE, Coord(0), Coord(0), Flags(0)))), (!made).then_some(0));
    }

    #[test]
    fn only_a_large_system_surface_takes_the_screen(pool in POOL_DEFAULT..=POOL_SYSTEMMEM, width in 1u32..16, height in 1u32..16) {
        let mut world = device_world(pool, None);
        let full = BTreeMap::new();
        let Resourcing { objects, guest } = world.lent();
        let step = GetFrontBuffer::<Face>::start(Fronted { objects, full: &full, shown: [width, height, 0, 0], guest }, (DEVICE, SURFACE));
        let fits = pool == POOL_SYSTEMMEM && width <= 8 && height <= 8;
        prop_assert_eq!(done(step), (!fits).then_some(INVALIDCALL));
    }
}
