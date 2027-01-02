//! 作る関数を、装置一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{Bool32, D3dFormat, D3dPool, DataLength, Flags, Number, ValueType};
use sake_winapi::guest::Va;

use super::buffers::{Asked, Indices, Vertices};
use super::surfaces::{DepthStencil, ImageSurface, RenderTarget};
use super::textures::{Flat, Volume};
use super::*;
use crate::d3d8::adapter::tests::TABLES;
use crate::d3d8::fixed::tests::{AT, DEVICE, Thing, World};

const OUT: Va = Va::new(AT);
/// 位置 (XYZ) だけの頂点の形。
const XYZ: u32 = 2;
const A8R8G8B8: u32 = 21;
const D24S8: u32 = 75;
const INDEX32: u32 = 102;

fn queried(world: &mut World) -> Queried<'_, Thing> {
    let lent = world.lent();
    Queried { objects: lent.objects, tables: &TABLES, shown: [640, 480, 60, A8R8G8B8 + 1], guest: lent.guest }
}

/// 判断が作るか、書いた語。
fn judged<R: Requested + 'static>(world: &mut World, args: R::Args) -> (bool, [u32; 1]) {
    world.put(AT, &[7]);
    let step = Create::<Thing, R>::start(queried(world), args);
    let asked = matches!(step, Ok(Step::Ask(NewResource { owner: 1, .. }, OUT)));
    (asked, world.read(AT))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_a_makeable_thing_is_asked_for(length in 0u32..100) {
        let mut world = World::new();
        let long = length >= 12;
        let kept = if long { 7 } else { 0 };
        let buffer = (DEVICE, DataLength(length), Flags(0), Flags(XYZ), D3dPool(0), OUT);
        prop_assert_eq!(judged::<Vertices>(&mut world, buffer), (long, [kept]));
        let image = (DEVICE, Number(length), Number(4), D3dFormat(A8R8G8B8), OUT);
        prop_assert_eq!(judged::<ImageSurface>(&mut world, image), (length != 0, [if length != 0 { 7 } else { 0 }]));
        let target = (DEVICE, Number(4), Number(4), D3dFormat(0), ValueType(0), Bool32(0), OUT);
        prop_assert_eq!(judged::<RenderTarget>(&mut world, target), (false, [7]));
        let drawn = (DEVICE, Number(4), Number(4), D3dFormat(A8R8G8B8), ValueType(0), Bool32(0), OUT);
        prop_assert_eq!(judged::<RenderTarget>(&mut world, drawn), (true, [7]));
        let depth = (DEVICE, Number(4), Number(4), D3dFormat(D24S8), ValueType(0), OUT);
        let unmeasured = Create::<Thing, DepthStencil>::start(queried(&mut world), depth);
        prop_assert!(matches!(unmeasured, Err(Halt::Refused(_))));
        let flat = (DEVICE, Number(0), Number(4), Number(0), Flags(0), D3dFormat(A8R8G8B8), D3dPool(0), OUT);
        prop_assert_eq!(judged::<Flat>(&mut world, flat), (false, [0]));
        let volume = (DEVICE, Number(4096), Number(4), Number(4), Number(0), Flags(0), D3dFormat(A8R8G8B8), D3dPool(0), OUT);
        let refused = Create::<Thing, Volume>::start(queried(&mut world), volume);
        prop_assert!(matches!(refused, Err(Halt::Refused(_))));
        let deep = (DEVICE, Number(4), Number(4), Number(1), Flags(2), D3dFormat(91), D3dPool(0), OUT);
        let depth_texture = Create::<Thing, Flat>::start(queried(&mut world), deep);
        prop_assert!(matches!(depth_texture, Err(Halt::Refused(_))));
        let sampled = (DEVICE, Number(4), Number(4), Number(1), Flags(0), D3dFormat(91), D3dPool(0), OUT);
        prop_assert_eq!(judged::<Flat>(&mut world, sampled), (true, [7]));
        let lone = (DEVICE, Number(4), Number(4), D3dFormat(91), OUT);
        prop_assert_eq!(judged::<ImageSurface>(&mut world, lone), (false, [0]));
    }

    #[test]
    fn a_buffer_asks_for_what_was_given(length in 12u32..100, format in prop_oneof![0u32..101, 103u32..200]) {
        let mut world = World::new();
        let step = Create::<Thing, Vertices>::start(queried(&mut world), (DEVICE, DataLength(length), Flags(0), Flags(XYZ), D3dPool(0), OUT));
        let right = matches!(step, Ok(Step::Ask(NewResource { owner: 1, made: Made::Buffer(Asked { usage: 0, pool: 0, length: asked, form: XYZ, indices: false }) }, OUT)) if asked == length);
        prop_assert!(right);
        let strange = (DEVICE, DataLength(64), Flags(0), D3dFormat(format), D3dPool(0), OUT);
        prop_assert_eq!(judged::<Indices>(&mut world, strange), (false, [0]));
        let step = Create::<Thing, Indices>::start(queried(&mut world), (DEVICE, DataLength(length), Flags(0), D3dFormat(INDEX32), D3dPool(1), OUT));
        let right = matches!(step, Ok(Step::Ask(NewResource { owner: 1, made: Made::Buffer(Asked { usage: 0, pool: 1, length: asked, form: INDEX32, indices: true }) }, OUT)) if asked == length);
        prop_assert!(right);
    }

    #[test]
    fn a_made_thing_is_written(made in any::<u32>()) {
        let mut world = World::new();
        let resumed = Create::<Thing, Vertices>::resume(queried(&mut world), OUT, made).map(|step| matches!(step, Step::Done(answer) if answer.value == D3D_OK));
        prop_assert_eq!(resumed, Ok(true));
        let written: [u32; 1] = world.read(AT);
        prop_assert_eq!(written, [made]);
    }
}
