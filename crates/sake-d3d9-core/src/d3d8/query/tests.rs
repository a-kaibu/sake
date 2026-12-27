//! 形を尋ねる方法を、テクスチャと面の表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Index, Number};
use sake_winapi::guest::Va;

use super::*;
use crate::common::table::Object;
use crate::d3d8::resource::tests::{AT, World};

const TEXTURE: ComObject = ComObject(1);
const LEVEL: ComObject = ComObject(2);
const SURFACE: ComObject = ComObject(3);

enum Thing {
    Texture { layout: Layout, lod: u32, shapes: Vec<Shape> },
    Level,
    Surface(Shape),
}

impl Shaped for Thing {
    fn textured(&mut self) -> Option<Textured<'_>> {
        match self {
            Thing::Texture { layout, lod, shapes } => Some(Textured { layout: *layout, levels: u32::try_from(shapes.len()).ok()?, lod }),
            Thing::Level | Thing::Surface(_) => None,
        }
    }

    fn level_shape(&self, index: usize) -> Option<Shape> {
        match self {
            Thing::Texture { shapes, .. } => shapes.get(index).copied(),
            Thing::Level | Thing::Surface(_) => None,
        }
    }

    fn pictured(&self) -> Pictured {
        match self {
            Thing::Surface(shape) => Pictured::Surface(*shape),
            Thing::Level => Pictured::Level { texture: TEXTURE.0, index: 0 },
            Thing::Texture { .. } => Pictured::Other,
        }
    }
}

/// A8R8G8B8 の `width` × 4 の面。
fn shape(width: u32, pool: u32, usage: u32) -> Shape {
    Shape { format: 21, usage, pool, samples: 0, width, height: 4, depth: 1 }
}

/// テクスチャと、その段の面と、自分の中身を持つ面の世界。
fn world(layout: Layout, width: u32, pool: u32, usage: u32) -> World<Thing> {
    let shapes = vec![shape(width, pool, 0), shape(width.div_ceil(2), pool, 0)];
    let texture = Thing::Texture { layout, lod: 0, shapes };
    World::over([(TEXTURE.0, Object::new(1, None, texture)), (LEVEL.0, Object::new(0, None, Thing::Level)), (SURFACE.0, Object::new(1, None, Thing::Surface(shape(width, pool, usage))))])
}

fn ok() -> Result<Answer, Halt> {
    Ok(Answer::new(D3D_OK))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_level_shows_its_shape(width in 1u32..64, usage in 0u32..3, level in 0u32..4) {
        let mut world = world(Layout::Flat, width, 1, usage);
        prop_assert_eq!(get_desc(world.lent(), (SURFACE, Va::new(AT))), ok());
        let desc: [u32; 8] = world.read(AT);
        let size = if usage == 0 { width.wrapping_mul(16) } else { 0 };
        prop_assert_eq!(desc, [21, 1, usage, 1, size, 0, width, 4]);
        prop_assert_eq!(get_desc(world.lent(), (LEVEL, Va::new(AT))), ok());
        let desc: [u32; 8] = world.read(AT);
        prop_assert_eq!(desc, [21, 1, 0, 1, width.wrapping_mul(16), 0, width, 4]);
        prop_assert_eq!(get_volume_desc(world.lent(), (LEVEL, Va::new(AT))), ok());
        let desc: [u32; 8] = world.read(AT);
        prop_assert_eq!(desc, [21, 2, 0, 1, width.wrapping_mul(16), width, 4, 1]);
        let got = get_level_desc(world.lent(), (TEXTURE, Index(level), Va::new(AT)));
        prop_assert_eq!(got, if level < 2 { ok() } else { Ok(Answer::new(INVALIDCALL)) });
        prop_assert_eq!(get_desc(world.lent(), (TEXTURE, Va::new(AT))), Err(not_object()));
    }

    #[test]
    fn a_managed_texture_keeps_its_lod(pool in 0u32..3, lod in any::<u32>()) {
        let mut world = world(Layout::Flat, 8, pool, 0);
        prop_assert_eq!(get_level_count(world.lent(), (TEXTURE,)), Ok(Answer::new(2)));
        prop_assert_eq!(set_lod(world.lent(), (TEXTURE, Number(lod))), Ok(Answer::new(0)));
        let kept = if pool == POOL_MANAGED { lod.min(1) } else { 0 };
        prop_assert_eq!(get_lod(world.lent(), (TEXTURE,)), Ok(Answer::new(kept)));
        prop_assert_eq!(get_lod(world.lent(), (SURFACE,)), Err(not_object()));
    }
}
