//! 描画の写しを、二段の 32 ビットのテクスチャで動かす。

use proptest::prelude::*;
use sake_raster::geom::Rect;
use sake_winapi::args::{ComObject, DataLength, Number};
use sake_winapi::guest::Va;

use super::*;
use crate::common::table::Object;
use crate::d3d8::fixed::tests::Thing;
use crate::d3d8::image::{POOL_MANAGED, POOL_SYSTEMMEM, Shape};
use crate::d3d8::lock::tests::{Face, Own, PIXELS, TEXTURE, own};
use crate::d3d8::resource::tests::World;
use crate::d3d8::update::Layout;

const DEVICE: ComObject = ComObject(1);
/// 段 0 と段 1 の一辺。
const SIDES: [u32; 2] = [8, 4];

fn level(pool: u32, side: u32, base: u32) -> Own {
    let first = own(pool);
    Own { shape: Shape { width: side, height: side, ..first.shape }, base: Some(Va::new(base)), seen: None, ..first }
}

/// 二段のテクスチャと装置の表。ゲストの画素は 0。
fn world(pool: u32) -> World<Face> {
    let images = vec![level(pool, SIDES[0], PIXELS), level(pool, SIDES[1], PIXELS.wrapping_add(0x100))];
    let texture = Face::Texture { layout: Layout::Flat, images, marks: vec![Dirty::none()], lod: 0 };
    let mut world = World::over([(DEVICE.0, Object::new(1, None, Face::Device(Thing::device()))), (TEXTURE.0, Object::new(1, Some(DEVICE.0), texture))]);
    world.map(PIXELS, 0x140);
    world
}

fn copies(world: &mut World<Face>) -> [Option<Vec<u8>>; 2] {
    [0, 1].map(|index| latch(&mut world.objects, Spot::Level { texture: TEXTURE.0, index }).ok().and_then(|(found, ..)| found.seen.clone()))
}

fn seen(world: &mut World<Face>) {
    let lent = world.lent();
    let mut guest = lent.guest;
    see(lent.objects, &mut guest, TEXTURE.0).expect("写す");
}

/// ゲストの全ての画素を `byte` にする。
fn paint(world: &mut World<Face>, byte: u8) {
    world.lent().guest.write(Va::new(PIXELS), &[byte; 0x140]).expect("書ける番地");
}

fn mark(world: &mut World<Face>, part: Area) {
    let bounds = Area { rect: Rect { left: 0, top: 0, right: 8, bottom: 8 }, front: 0, back: 1 };
    let marks = world.objects.get_mut(&TEXTURE.0).and_then(|object| object.kind.marks()).expect("記録");
    for dirty in marks {
        dirty.add(bounds, part);
    }
}

/// 写しの中で 0 でない画素の位置。
fn changed(copy: Option<&Vec<u8>>) -> Vec<usize> {
    copy.iter().flat_map(|bytes| bytes.as_chunks::<4>().0.iter().enumerate()).filter(|(_, pixel)| pixel.iter().any(|byte| *byte != 0)).map(|(at, _)| at).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_the_changed_part_of_a_copy_moves(left in 0u32..8, top in 0u32..8, byte in 1u8..) {
        let mut world = world(POOL_MANAGED);
        seen(&mut world);
        paint(&mut world, byte);
        seen(&mut world);
        prop_assert_eq!(copies(&mut world), [Some(vec![0; 256]), Some(vec![0; 64])]);
        mark(&mut world, Area { rect: Rect { left, top, right: left.wrapping_add(1), bottom: top.wrapping_add(1) }, front: 0, back: 1 });
        seen(&mut world);
        let [first, second] = copies(&mut world);
        prop_assert_eq!(changed(first.as_ref()), vec![sake_num::host_len(top.wrapping_mul(8).wrapping_add(left))]);
        prop_assert_eq!(changed(second.as_ref()), vec![sake_num::host_len((top / 2).wrapping_mul(4).wrapping_add(left / 2))]);
    }

    #[test]
    fn forgetting_drops_every_copy(byte in 1u8..) {
        let mut world = world(POOL_MANAGED);
        seen(&mut world);
        paint(&mut world, byte);
        forget(&mut world.objects, TEXTURE.0).expect("捨てる");
        prop_assert_eq!(copies(&mut world), [None, None]);
        seen(&mut world);
        prop_assert_eq!(copies(&mut world), [Some(vec![byte; 256]), Some(vec![byte; 64])]);
    }

    #[test]
    fn preloading_sends_the_texture(pool in prop_oneof![Just(POOL_MANAGED), Just(POOL_SYSTEMMEM)]) {
        let mut world = world(pool);
        pre_load(world.lent(), (TEXTURE,)).expect("PreLoad");
        prop_assert_eq!(copies(&mut world)[1].is_some(), pool == POOL_MANAGED);
    }

    #[test]
    fn a_new_lod_drops_the_copies(lod in 0u32..4) {
        let mut world = world(POOL_MANAGED);
        seen(&mut world);
        set_lod(world.lent(), (TEXTURE, Number(lod))).expect("SetLOD");
        prop_assert_eq!(copies(&mut world)[0].is_some(), lod == 0);
    }

    #[test]
    fn discarding_drops_the_copies(bytes in any::<u32>(), pool in prop_oneof![Just(POOL_MANAGED), Just(POOL_SYSTEMMEM)]) {
        let mut world = world(pool);
        seen(&mut world);
        prop_assert_eq!(discard_bytes(world.lent(), (DEVICE, DataLength(bytes))), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(copies(&mut world)[0].is_none(), pool == POOL_MANAGED);
    }
}
