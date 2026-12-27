//! 描く先の切り替えを、装置一つと面の表で動かす。

use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::*;
use crate::common::table::Object;
use crate::d3d8::bound::tests::lent;
use crate::d3d8::fixed::tests::{DEPTH, DEVICE, TARGET, Thing, World};
use crate::d3d8::query::{Pictured, Textured};

impl Shaped for Thing {
    fn textured(&mut self) -> Option<Textured<'_>> {
        None
    }

    fn level_shape(&self, _: usize) -> Option<Shape> {
        None
    }

    fn pictured(&self) -> Pictured {
        match self {
            Thing::Surface(shape) => Pictured::Surface(*shape),
            Thing::Device(_) | Thing::Held(_) | Thing::Other => Pictured::Other,
        }
    }
}

const NEW_TARGET: ComObject = ComObject(30);
const NEW_DEPTH: ComObject = ComObject(31);

fn surface(width: u32, height: u32, usage: u32, samples: u32) -> Shape {
    Shape { format: 21, usage, pool: 0, width, height, depth: 1, samples }
}

/// 参照のある新しい描く先と深度の面を足した世界。
fn world(target: Shape, depth: Shape) -> World {
    let mut world = World::new();
    let made = [(TARGET, surface(8, 8, USAGE_RENDERTARGET, 0)), (DEPTH, surface(8, 8, USAGE_DEPTHSTENCIL, 0)), (NEW_TARGET.0, target), (NEW_DEPTH.0, depth)];
    for (at, shape) in made {
        world.objects.insert(at, Object::new(1, None, Thing::Surface(shape)));
    }
    for at in [TARGET, DEPTH] {
        pin(&mut world.objects, at).expect("初めの面を留める");
    }
    world
}

fn pins(world: &World) -> [Option<u32>; 4] {
    [TARGET, DEPTH, NEW_TARGET.0, NEW_DEPTH.0].map(|at| world.objects.get(&at).map(|object| object.pins))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_new_target_takes_the_whole_view(width in 1u32..4096, height in 1u32..4096) {
        let mut world = world(surface(width, height, USAGE_RENDERTARGET, 0), surface(width, height, USAGE_DEPTHSTENCIL, 0));
        let answer = SetRenderTarget::run(lent(&mut world), (DEVICE, NEW_TARGET, NEW_DEPTH)).map(|(value, freed)| (value, freed.is_empty()));
        prop_assert_eq!(answer, Ok((D3D_OK, true)));
        prop_assert_eq!(pins(&world), [Some(0), Some(0), Some(1), Some(1)]);
        let parts = device(&mut world.objects, DEVICE).expect("装置");
        prop_assert_eq!((*parts.target, *parts.depth), (NEW_TARGET.0, Some(NEW_DEPTH.0)));
        prop_assert_eq!(parts.state.values.get(&Key::Viewport).cloned(), Some(full_view(Size { width, height })));
        let answer = SetRenderTarget::run(lent(&mut world), (DEVICE, ComObject(0), ComObject(0))).map(|(value, _)| value);
        prop_assert_eq!(answer, Ok(D3D_OK));
        prop_assert_eq!(pins(&world), [Some(0), Some(0), Some(1), Some(0)]);
    }

    #[test]
    fn only_a_fitting_depth_surface_is_taken(width in 2u32..4096, samples in 1u32..16) {
        let target = surface(width, width, USAGE_RENDERTARGET, 0);
        let short = surface(width, width.wrapping_sub(1), USAGE_DEPTHSTENCIL, 0);
        let mut small = world(target, short);
        let answer = SetRenderTarget::run(lent(&mut small), (DEVICE, NEW_TARGET, NEW_DEPTH)).map(|(value, _)| value);
        prop_assert_eq!(answer, Ok(INVALIDCALL));
        prop_assert_eq!(pins(&small), [Some(1), Some(1), Some(0), Some(0)]);
        let answer = SetRenderTarget::run(lent(&mut small), (DEVICE, NEW_DEPTH, ComObject(0))).map(|(value, _)| value);
        prop_assert_eq!(answer, Ok(INVALIDCALL));
        let mut sampled = world(target, surface(width, width, USAGE_DEPTHSTENCIL, samples));
        let answer = SetRenderTarget::run(lent(&mut sampled), (DEVICE, NEW_TARGET, NEW_DEPTH)).map(|(value, _)| value);
        prop_assert_eq!(answer, Err(Halt::Refused(D3d8Case::SurfaceShape.into())));
    }
}
