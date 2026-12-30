//! 切り取り・視野・パレットの方法を、装置を持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World, answer};
use super::super::fixed::get_words;

const FROM: u32 = AT;
const OUT: u32 = AT.wrapping_add(0x1000);

fn done() -> Result<(u32, Cleanup<Va>), Halt> {
    Ok((D3D_OK, Cleanup::default()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn vertex_processing_stays_on_the_hardware(software in any::<u32>()) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        prop_assert_eq!(get_software_vertex_processing(world.lent(), (device,)), Err(refused(D3d9Case::DeviceBehavior)));
        device_mut(&mut world.objects, DEVICE).expect("装置").creation = [0, 1, 0, 0x40];
        prop_assert_eq!(get_software_vertex_processing(world.lent(), (device,)), answer(0));
        let expected = if software == 0 { D3D_OK } else { INVALIDCALL };
        prop_assert_eq!(set_software_vertex_processing(world.lent(), (device, Bool32(software))), answer(expected));
    }

    #[test]
    fn planes_read_back(index in 0u32..6, plane in prop::array::uniform4(any::<u32>())) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        world.put(FROM, &plane);
        prop_assert_eq!(SetClipPlane::run(world.lent(), (device, Index(index), Va::new(FROM))), done());
        prop_assert_eq!(get_clip_plane(world.lent(), (device, Index(index), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<4>(OUT), plane);
        prop_assert_eq!(SetClipPlane::run(world.lent(), (device, Index(6), Va::new(FROM))), Err(refused(D3d9Case::PlaneIndex)));
        prop_assert_eq!(get_clip_plane(world.lent(), (device, Index(100), Va::new(OUT))), Err(refused(D3d9Case::PlaneIndex)));
    }

    #[test]
    fn the_patch_mode_reads_back(segments in any::<u32>()) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        prop_assert_eq!(SetNPatchMode::run(world.lent(), (device, SingleBits(segments))), done());
        prop_assert_eq!(get_n_patch_mode(world.lent(), (device,)), Ok(Answer::single(segments)));
    }

    #[test]
    fn a_viewport_reads_back(given in prop::array::uniform6(any::<u32>())) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        world.put(FROM, &given);
        prop_assert_eq!(SetViewport::run(world.lent(), (device, Va::new(FROM))), done());
        prop_assert_eq!(get_words::<ViewportKey>(world.lent(), (device, Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<6>(OUT), Viewport::new(given).words());
    }

    #[test]
    fn the_clip_status_and_palettes_read_back(status in prop::array::uniform2(any::<u32>()), color in any::<u32>(), index in any::<u32>()) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        world.put(FROM, &status);
        prop_assert_eq!(set_clip_status(world.lent(), (device, Va::new(FROM))), answer(D3D_OK));
        prop_assert_eq!(get_clip_status(world.lent(), (device, Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<2>(OUT), status);
        prop_assert_eq!(SetCurrentTexturePalette::run(world.lent(), (device, Index(index))), Err(refused(D3d9Case::PaletteUnset)));
        prop_assert!(matches!(get_palette_entries(world.lent(), (device, Index(index), Va::new(OUT))), Err(Halt::Fault(_))));
        world.put(FROM, &[color; COLORS]);
        prop_assert_eq!(set_palette_entries(world.lent(), (device, Index(index), Va::new(FROM))), answer(D3D_OK));
        prop_assert_eq!(get_palette_entries(world.lent(), (device, Index(index), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<COLORS>(OUT), [color; COLORS]);
        prop_assert_eq!(SetCurrentTexturePalette::run(world.lent(), (device, Index(index))), done());
    }

    #[test]
    fn a_gamma_ramp_reads_back(value in any::<u32>()) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        world.put(FROM, &[value; RAMP]);
        prop_assert_eq!(set_gamma_ramp(world.lent(), (device, Index(0), Flags(0), Va::new(FROM))), answer(0));
        prop_assert_eq!(get_gamma_ramp(world.lent(), (device, Index(0), Va::new(OUT))), answer(0));
        prop_assert_eq!(world.words::<RAMP>(OUT), [value; RAMP]);
        prop_assert_eq!(get_gamma_ramp(world.lent(), (device, Index(1), Va::new(OUT))), Err(refused(D3d9Case::BackBufferIndex)));
    }
}
