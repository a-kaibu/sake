//! 面とテクスチャの写しを、装置と面とテクスチャの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;

use super::*;
use crate::common::table::Object;
use crate::d3d8::fixed::tests::Thing;
use crate::d3d8::image::{POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM};
use crate::d3d8::lock::lock_surface;
use crate::d3d8::lock::tests::{Face, LEVEL, Own, PIXELS, SURFACE, TEXTURE, answer, own, put, world};
use crate::d3d8::resource::tests::{AT, World};
use crate::d3d8::update::Layout;

const DEVICE: ComObject = ComObject(1);
const OTHER: ComObject = ComObject(5);
const TARGET: ComObject = ComObject(6);
const LENGTH: usize = 256;
const RECTS: u32 = AT;

/// 画素を自分で持つ面。
fn hosted(pool: u32, fill: u8) -> Own {
    let mut made = own(pool);
    made.base = None;
    made.host = Some(vec![fill; LENGTH]);
    made
}

/// 装置と、ゲストの画素を持つ面を足した世界。
fn copies() -> World<Face> {
    let mut world = world(Layout::Flat, POOL_SYSTEMMEM);
    world.map(PIXELS, LENGTH);
    world.objects.insert(DEVICE.0, Object::new(1, None, Face::Device(Thing::device())));
    world.objects.insert(OTHER.0, Object::new(1, None, Face::Surface(hosted(POOL_MANAGED, 7))));
    let texture = Face::Texture { layout: Layout::Flat, images: vec![hosted(POOL_DEFAULT, 0)], marks: vec![Dirty::none()], lod: 0 };
    world.objects.insert(TARGET.0, Object::new(1, None, texture));
    world
}

fn pixels(world: &mut World<Face>, texture: ComObject) -> Option<Vec<u8>> {
    let object = world.objects.get_mut(&texture.0)?;
    let level = matches!(object.kind, Face::Texture { .. }).then_some(0);
    object.kind.latch(level)?.host.cloned()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn rectangles_are_copied(right in 1u32..8, bottom in 1u32..8) {
        let mut world = copies();
        put(&mut world, RECTS, &[0, 0, right, bottom]);
        let asked = (DEVICE, OTHER, Va::new(RECTS), DataLength(1), SURFACE, Va::new(0));
        prop_assert_eq!(answer(copy_rects(world.lent(), asked)), D3D_OK);
        let mut guest = vec![0; LENGTH];
        world.lent().guest.read_into(Va::new(PIXELS), &mut guest).expect("読める番地");
        let inside = |at: usize| at / 4 % 8 < sake_num::host_len(right) && at / 32 < sake_num::host_len(bottom);
        let copied = guest.iter().enumerate().all(|(at, byte)| *byte == if inside(at) { 7 } else { 0 });
        prop_assert!(copied);
    }

    #[test]
    fn a_bad_copy_is_refused(count in 1u32..4) {
        let mut world = copies();
        let same = (DEVICE, SURFACE, Va::new(0), DataLength(0), SURFACE, Va::new(0));
        prop_assert_eq!(answer(copy_rects(world.lent(), same)), INVALIDCALL);
        put(&mut world, RECTS, &[0, 0, 9, 9]);
        let outside = (DEVICE, OTHER, Va::new(RECTS), DataLength(count), SURFACE, Va::new(0));
        prop_assert_eq!(answer(copy_rects(world.lent(), outside)), INVALIDCALL);
        prop_assert_eq!(answer(lock_surface(world.lent(), (SURFACE, Va::new(RECTS), Va::new(0), Flags(0)))), D3D_OK);
        let locked = (DEVICE, OTHER, Va::new(0), DataLength(0), SURFACE, Va::new(0));
        prop_assert_eq!(answer(copy_rects(world.lent(), locked)), INVALIDCALL);
    }

    #[test]
    fn only_followed_levels_take_a_copy(pool in 0u32..4, layout in proptest::sample::select(vec![Layout::Flat, Layout::Cube])) {
        let flat = layout == Layout::Flat;
        let expected = pool == POOL_DEFAULT || flat && (pool == POOL_SYSTEMMEM || pool == POOL_MANAGED);
        prop_assert_eq!(is_followed(layout, pool), expected);
    }

    #[test]
    fn a_copy_marks_the_whole_system_level(right in 1u32..8, count in 0u32..2) {
        let mut world = copies();
        put(&mut world, RECTS, &[0, 0, right, 1]);
        let asked = (DEVICE, OTHER, Va::new(RECTS), DataLength(count), LEVEL, Va::new(0));
        prop_assert_eq!(answer(copy_rects(world.lent(), asked)), D3D_OK);
        let marked = world.objects.get_mut(&TEXTURE.0).and_then(|object| object.kind.marks()).and_then(|marks| marks.first()).map(|dirty| dirty.parts().to_vec());
        prop_assert_eq!(marked, Some(vec![Area { rect: Rect { left: 0, top: 0, right: 8, bottom: 8 }, front: 0, back: 1 }]));
    }

    #[test]
    fn only_the_marked_part_is_updated(right in 1u32..8) {
        let mut world = copies();
        let images = world.objects.get_mut(&TEXTURE.0).map(|object| &mut object.kind);
        if let Some(Face::Texture { images, marks, .. }) = images {
            *images = vec![hosted(POOL_SYSTEMMEM, 9)];
            marks[0].add(images[0].shape.area(), Area { rect: Rect { left: 0, top: 0, right, bottom: 1 }, front: 0, back: 1 });
        }
        prop_assert_eq!(answer(update_texture(world.lent(), (DEVICE, TEXTURE, TARGET))), D3D_OK);
        let written = pixels(&mut world, TARGET).unwrap_or_default();
        let marked = sake_num::host_len(right.wrapping_mul(4));
        let updated = written.iter().enumerate().all(|(at, byte)| *byte == if at < marked { 9 } else { 0 });
        prop_assert!(updated);
        prop_assert_eq!(answer(update_texture(world.lent(), (DEVICE, TEXTURE, TARGET))), D3D_OK);
        prop_assert_eq!(answer(update_texture(world.lent(), (DEVICE, TARGET, TEXTURE))), INVALIDCALL);
    }
}
