//! 描く先と深度の面の方法。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World, answer, buffer, surface};

const SURFACE: u32 = 2;
const OUT: u32 = AT;

fn world(usage: u32) -> World {
    World::with([(SURFACE, surface(usage))])
}

fn made(outcome: Result<Outcome, Halt>) -> Option<(Shape, Va)> {
    match outcome {
        Ok(Outcome::Make(NewChild { kind: Wanted::Ready(Kind::Surface(Surface::Own { image, .. })), .. }, out)) => Some((image.shape, out)),
        Ok(Outcome::Make(NewChild { kind: Wanted::Windowed(shape), .. }, out)) => Some((shape, out)),
        _ => None,
    }
}

fn create<M: Making<Args = (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va)>>(world: &mut World, width: u32, format: u32) -> Result<Outcome, Halt> {
    M::run(world.lent(), (ComObject(DEVICE), Number(width), Number(4), D3dFormat(format), ValueType(0), Number(0), Bool32(1), Va::new(OUT), Va::new(0)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_target_is_made_with_a_side(width in 0u32..64) {
        let mut world = world(0);
        let outcome = create::<RenderTarget>(&mut world, width, A8R8G8B8);
        if width == 0 {
            prop_assert!(matches!(outcome, Ok(Outcome::Answer(INVALIDCALL))));
        } else {
            let shape = Shape { format: A8R8G8B8, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width, height: 4, depth: 1 };
            prop_assert_eq!(made(outcome), Some((shape, Va::new(OUT))));
        }
    }

    #[test]
    fn a_depth_surface_is_made_in_default(width in 1u32..64) {
        let mut world = world(0);
        let format = DepthFormat::D24S8.word();
        let expected = depth_image(DepthFormat::D24S8, Size { width, height: 4 }, [0, 0]).shape;
        prop_assert_eq!(made(create::<DepthStencil>(&mut world, width, format)), Some((expected, Va::new(OUT))));
        prop_assert!(matches!(create::<DepthStencil>(&mut world, width, A8R8G8B8), Ok(Outcome::Answer(INVALIDCALL))));
    }

    #[test]
    fn only_a_target_can_be_drawn_on(index in any::<u32>()) {
        let device_ = ComObject(DEVICE);
        let mut plain = world(0);
        prop_assert_eq!(SetRenderTarget::run(plain.lent(), (device_, Index(0), ComObject(SURFACE))), Ok((INVALIDCALL, Cleanup::default())));
        prop_assert_eq!(SetRenderTarget::run(plain.lent(), (device_, Index(0), ComObject(0))), Ok((INVALIDCALL, Cleanup::default())));
        let mut world = world(USAGE_RENDERTARGET);
        let result = SetRenderTarget::run(world.lent(), (device_, Index(index), ComObject(SURFACE))).map(|(value, _)| value);
        match index {
            0 => {
                prop_assert_eq!(result, Ok(D3D_OK));
                prop_assert_eq!(device(&world.objects, DEVICE).map(|device| device.target), Ok(SURFACE));
            }
            1..=TARGETS => prop_assert_eq!(result, Err(refused(D3d9Case::TargetIndex))),
            _ => prop_assert_eq!(result, Ok(INVALIDCALL)),
        }
    }

    #[test]
    fn a_depth_surface_is_bound_and_read(usage in 0u32..2) {
        let device_ = ComObject(DEVICE);
        let mut world = world(usage);
        prop_assert_eq!(get_depth_stencil_surface(world.lent(), (device_, Va::new(OUT))), answer(NOTFOUND));
        prop_assert_eq!(SetDepthStencilSurface::run(world.lent(), (device_, ComObject(SURFACE))), Ok((INVALIDCALL, Cleanup::default())));
        let format = DepthFormat::D16;
        let image = depth_image(format, Size { width: 4, height: 4 }, [0, 0]);
        let depth = SURFACE.wrapping_add(1);
        world.add(depth, Kind::Surface(Surface::Own { device: DEVICE, image }));
        prop_assert_eq!(SetDepthStencilSurface::run(world.lent(), (device_, ComObject(depth))), Ok((D3D_OK, Cleanup::default())));
        prop_assert_eq!(get_depth_stencil_surface(world.lent(), (device_, Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), depth);
        prop_assert_eq!(world.refs(depth), Some(2));
        prop_assert_eq!(SetDepthStencilSurface::run(world.lent(), (device_, ComObject(0))).map(|(value, _)| value), Ok(D3D_OK));
    }

    #[test]
    fn default_resources_take_video_memory(pool in 0u32..4) {
        let mut world = world(0);
        world.add(SURFACE.wrapping_add(1), Kind::VertexBuffer(buffer(pool)));
        let used = if pool == POOL_DEFAULT { 80 } else { 64 };
        prop_assert_eq!(video_bytes(&world.objects, DEVICE), Ok(used));
        prop_assert_eq!(get_available_texture_mem(world.lent(), (ComObject(DEVICE),)), answer(texture_memory_left(used)));
    }
}
