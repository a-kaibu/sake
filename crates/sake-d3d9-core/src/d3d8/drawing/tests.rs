//! 描画の読み方を、装置と流れとテクスチャを持つ小さな表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Index, ValueType};
use sake_winapi::guest::Va;

use super::calls::{DrawUp, draw_indexed_primitive, draw_primitive};
use super::processing::process_vertices;
use super::*;
use crate::common::reclaim::Reclaiming;
use crate::common::table::Object;
use crate::d3d8::buffer::Buffer;
use crate::d3d8::fixed::device;
use crate::d3d8::fixed::tests::{DEVICE, Thing};
use crate::d3d8::image::{POOL_DEFAULT, POOL_MANAGED};
use crate::d3d8::lock::tests::{Face, PIXELS, SURFACE, TEXTURE, own, world};
use crate::d3d8::resource::tests::World;
use crate::d3d8::update::Layout;

/// 頂点のバッファの番地。
const BUFFER: u32 = 20;

fn drawing() -> World<Face> {
    let buffer = Buffer { usage: 0, pool: 0, length: 64, form: 2, base: Va::new(PIXELS) };
    World::over([(DEVICE.0, Object::new(1, None, Face::Device(Thing::device()))), (BUFFER, Object::new(1, None, Face::Buffer(buffer)))])
}

fn stream_on(world: &mut World<Face>, buffer: u32, stride: u32) {
    if let Ok(parts) = device(&mut world.objects, DEVICE) {
        drop(parts.state.put(Key::Stream(0), vec![buffer, stride]));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn only_a_device_draws(other in 100u32..200) {
        let mut world = drawing();
        let none = draw_primitive(world.lent(), (ComObject(other), ValueType(4), Index(0), DataLength(1)));
        prop_assert!(matches!(none, Err(Halt::Refused(_))));
        let buffer = sight(&world.objects, BUFFER).map(|found| found.target);
        prop_assert!(buffer.is_err());
        let processed = process_vertices(world.lent(), (ComObject(other), Va::new(0), Va::new(0), DataLength(1), ComObject(BUFFER), sake_winapi::args::Flags(0)));
        prop_assert!(processed.is_err());
    }

    #[test]
    fn a_stream_is_its_buffer(stride in 1u32..64) {
        let mut world = drawing();
        prop_assert!(numbered_stream(&world.objects, DEVICE.0, 0).is_err());
        stream_on(&mut world, BUFFER, stride);
        let found = numbered_stream(&world.objects, DEVICE.0, 0).map(|stream| (stream.base, stream.stride, stream.length));
        prop_assert_eq!(found, Ok((PIXELS, stride, Some(64))));
    }

    #[test]
    fn nothing_to_draw_is_not_planned(kind in 1u32..7) {
        let mut world = drawing();
        prop_assert!(matches!(planned(&world.objects, DEVICE.0, (kind, 0)), Ok(None)));
        let drawn = draw_primitive(world.lent(), (DEVICE, ValueType(kind), Index(0), DataLength(0)));
        prop_assert_eq!(drawn.map(|answer| answer.value), Ok(D3D_OK));
    }

    #[test]
    fn indices_are_needed_to_draw_by_them(count in 1u32..10) {
        let mut world = drawing();
        let none = draw_indexed_primitive(world.lent(), (DEVICE, ValueType(4), Index(0), DataLength(0), Index(0), DataLength(0)));
        prop_assert_eq!(none.map(|answer| answer.value), Ok(D3D_OK));
        stream_on(&mut world, BUFFER, 12);
        let unset = draw_indexed_primitive(world.lent(), (DEVICE, ValueType(4), Index(0), DataLength(3), Index(0), DataLength(count)));
        prop_assert!(matches!(unset, Err(Halt::Refused(_))));
    }

    #[test]
    fn a_user_draw_unbinds_the_stream(stride in 1u32..64) {
        let mut world = drawing();
        stream_on(&mut world, 0, stride);
        let drawn = DrawUp::<Face>::run(world.lent(), (DEVICE, ValueType(4), DataLength(0), Va::new(0), DataLength(stride)));
        prop_assert!(matches!(drawn, Ok((D3D_OK, _))));
        let unbound = sight(&world.objects, DEVICE.0).map(|found| found.state.word(Key::Stream(0), 1));
        prop_assert_eq!(unbound, Ok(0));
    }

    #[test]
    fn a_long_read_keeps_the_bytes(extra in 0u32..300, byte in any::<u8>()) {
        let mut world = drawing();
        let length = 0x1_0000_u32.wrapping_add(extra);
        world.map(PIXELS, host_len(length));
        let at = Va::new(PIXELS.wrapping_add(length).wrapping_sub(1));
        prop_assert!(world.lent().guest.write(at, &[byte]).is_ok());
        let bytes = memory::read(&mut world.lent().guest, PIXELS, length);
        prop_assert_eq!(bytes.map(|bytes| (bytes.len(), bytes.last().copied())), Ok((host_len(length), Some(byte))));
    }

    #[test]
    fn a_hosted_target_is_taken_out(fill in any::<u8>()) {
        let mut hosted = own(POOL_DEFAULT);
        hosted.base = None;
        hosted.host = Some(vec![fill; 4]);
        let mut world = World::over([(SURFACE.0, Object::new(1, None, Face::Surface(hosted)))]);
        let mut view = world.lent();
        let taken = memory::lift(view.objects, &mut view.guest, SURFACE.0).map(|(_, pixels)| pixels);
        prop_assert_eq!(taken, Ok(vec![fill; 4]));
    }

    #[test]
    fn a_drawn_texture_is_copied(byte in any::<u8>()) {
        let mut world = world(Layout::Flat, POOL_MANAGED);
        world.map(PIXELS, 256);
        world.objects.extend([(DEVICE.0, Object::new(1, None, Face::Device(Thing::device())))]);
        if let Some(Face::Texture { images, .. }) = world.objects.get_mut(&TEXTURE.0).map(|object| &mut object.kind) {
            for image in images {
                image.seen = None;
            }
        }
        if let Ok(parts) = device(&mut world.objects, DEVICE) {
            drop(parts.state.put(Key::Texture(0), vec![TEXTURE.0]));
        }
        prop_assert!(world.lent().guest.write(Va::new(PIXELS), &[byte]).is_ok());
        let mut view = world.lent();
        prop_assert_eq!(memory::see_textures(view.objects, &mut view.guest, DEVICE.0), Ok(()));
        let shapes = memory::shapes(&mut world.objects, DEVICE.0);
        prop_assert!(shapes.is_ok());
        if let Ok(shapes) = shapes {
            let held = memory::held(&world.objects, &shapes);
            let first = held.map(|held| held.first().and_then(Option::as_ref).and_then(|texture| texture.levels.first()?.as_ref()?.first()?.texels.first().copied()));
            prop_assert_eq!(first.map(|first| first == Some(byte)), Ok(true));
        }
    }
}
