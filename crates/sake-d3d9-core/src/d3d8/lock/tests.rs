//! Lock の方法を、面とテクスチャと段を持つ小さな表で動かす。

use proptest::prelude::*;
use sake_raster::geom::Rect;
use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::guest::Va;

use super::spot::{no_level, not_object};
use super::*;
use crate::common::Guid;
use crate::common::lives::{Refused, Remains};
use crate::common::table::Counting;
use crate::d3d8::bound::{Bindable, Binding};
use crate::d3d8::buffer::{Buffer, Buffered};
use crate::d3d8::drawing::{Drawn, Sight};
use crate::d3d8::query::{Pictured, Textured};
use crate::common::table::Object;
use crate::d3d8::image::{LOCK_READONLY, POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM};
use crate::d3d8::resource::tests::{AT, World};
use crate::d3d8::resource::{Container, Described, Resource};

use crate::d3d8::words::read_words;
use crate::d3d8::device::Extent;
use crate::d3d8::fixed::tests::Thing;
use crate::d3d8::fixed::{Deviced, Parts};

pub(in crate::d3d8) const TEXTURE: ComObject = ComObject(2);
pub(in crate::d3d8) const LEVEL: ComObject = ComObject(3);
pub(in crate::d3d8) const SURFACE: ComObject = ComObject(4);
const OUT: u32 = AT.wrapping_add(0x200);
const PART: u32 = AT.wrapping_add(0x100);
pub(in crate::d3d8) const PIXELS: u32 = 0x8000;
/// 段の一辺。
const SIDE: u32 = 8;

#[derive(Clone)]
pub(in crate::d3d8) struct Own {
    pub(in crate::d3d8) shape: Shape,
    pub(in crate::d3d8) base: Option<Va>,
    pub(in crate::d3d8) locked: bool,
    pub(in crate::d3d8) seen: Option<Vec<u8>>,
    pub(in crate::d3d8) host: Option<Vec<u8>>,
    pub(in crate::d3d8) buried: Option<Vec<u32>>,
}

impl Own {
    fn latch(&mut self) -> Latch<'_> {
        Latch { shape: self.shape, base: self.base, locked: &mut self.locked, seen: &mut self.seen, host: self.host.as_mut() }
    }
}

pub(in crate::d3d8) enum Face {
    Device(Thing),
    Buffer(Buffer),
    Texture { layout: Layout, images: Vec<Own>, marks: Vec<Dirty<Area>>, lod: u32 },
    Level,
    Surface(Own),
}

impl Shaped for Face {
    fn textured(&mut self) -> Option<Textured<'_>> {
        match self {
            Face::Texture { layout, images, lod, .. } => Some(Textured { layout: *layout, levels: u32::try_from(images.len()).ok()?.checked_div(layout.faces())?, lod }),
            Face::Device(_) | Face::Buffer(_) | Face::Level | Face::Surface(_) => None,
        }
    }

    fn level_shape(&self, index: usize) -> Option<Shape> {
        match self {
            Face::Texture { images, .. } => images.get(index).map(|image| image.shape),
            Face::Device(_) | Face::Buffer(_) | Face::Level | Face::Surface(_) => None,
        }
    }

    fn pictured(&self) -> Pictured {
        match self {
            Face::Surface(own) => Pictured::Surface(own.shape),
            Face::Level => Pictured::Level { texture: TEXTURE.0, index: 0 },
            Face::Device(_) | Face::Buffer(_) | Face::Texture { .. } => Pictured::Other,
        }
    }
}

impl Deviced for Face {
    fn device(&mut self) -> Option<Parts<'_>> {
        match self {
            Face::Device(thing) => thing.device(),
            Face::Buffer(_) | Face::Texture { .. } | Face::Level | Face::Surface(_) => None,
        }
    }

    fn extent(_: &Table<Self>, _: u32) -> Option<Extent> {
        None
    }
}

impl Latching for Face {
    fn latch(&mut self, level: Option<usize>) -> Option<Latch<'_>> {
        match (self, level) {
            (Face::Surface(own), None) => Some(own.latch()),
            (Face::Texture { images, .. }, Some(index)) => images.get_mut(index).map(Own::latch),
            (Face::Device(_) | Face::Buffer(_) | Face::Surface(_) | Face::Texture { .. } | Face::Level, _) => None,
        }
    }

    fn buried(&mut self, level: Option<usize>) -> Option<&mut Vec<u32>> {
        match (self, level) {
            (Face::Surface(own), None) => own.buried.as_mut(),
            (Face::Device(_) | Face::Buffer(_) | Face::Surface(_) | Face::Texture { .. } | Face::Level, _) => None,
        }
    }

    fn marks(&mut self) -> Option<&mut Vec<Dirty<Area>>> {
        match self {
            Face::Texture { marks, .. } => Some(marks),
            Face::Device(_) | Face::Buffer(_) | Face::Level | Face::Surface(_) => None,
        }
    }
}

impl Buffered for Face {
    fn buffer(&self) -> Option<&Buffer> {
        match self {
            Face::Buffer(buffer) => Some(buffer),
            Face::Device(_) | Face::Texture { .. } | Face::Level | Face::Surface(_) => None,
        }
    }
}

impl Counting<Vec<u8>> for Face {
    fn part_of(&self) -> Option<u32> {
        None
    }

    fn remains(self, _: u32, _: &mut Table<Self>) -> Result<Remains<Va>, Refused> {
        Ok(Remains::nothing())
    }
}

impl Bindable for Face {
    fn binding(&self) -> Binding {
        Binding::Other
    }
}

impl Described for Face {
    fn identities(&self) -> &'static [Guid] {
        &[]
    }

    fn resource(&self) -> Option<Resource> {
        match self {
            Face::Texture { images, .. } => Some(Resource { kind: 3, pool: images.first().map(|image| image.shape.pool) }),
            Face::Device(_) | Face::Buffer(_) | Face::Level | Face::Surface(_) => None,
        }
    }

    fn container(&self) -> Container {
        Container::Other
    }

    fn is_factory(&self) -> bool {
        false
    }
}

impl Drawn for Face {
    fn sight(&self) -> Option<Sight<'_>> {
        match self {
            Face::Device(thing) => thing.sight(),
            Face::Buffer(_) | Face::Texture { .. } | Face::Level | Face::Surface(_) => None,
        }
    }

    fn texels(&self, level: usize) -> Option<&[u8]> {
        match self {
            Face::Texture { images, .. } => images.get(level)?.seen.as_deref(),
            Face::Device(_) | Face::Buffer(_) | Face::Level | Face::Surface(_) => None,
        }
    }
}

pub(in crate::d3d8) fn own(pool: u32) -> Own {
    let shape = Shape { format: 21, usage: 0, pool, samples: 0, width: SIDE, height: SIDE, depth: 1 };
    Own { shape, base: Some(Va::new(PIXELS)), locked: false, seen: Some(vec![1]), host: None, buried: None }
}

pub(in crate::d3d8) fn world(layout: Layout, pool: u32) -> World<Face> {
    let faces = layout.faces();
    let texture = Face::Texture { layout, images: (0..faces).map(|_| own(pool)).collect(), marks: (0..faces).map(|_| Dirty::none()).collect(), lod: 0 };
    World::over([(TEXTURE.0, Object::new(1, None, texture)), (LEVEL.0, Object::new(1, None, Face::Level)), (SURFACE.0, Object::new(1, None, Face::Surface(own(pool))))])
}

pub(in crate::d3d8) fn read<const N: usize>(world: &mut World<Face>, at: u32) -> [u32; N] {
    read_words(&mut world.lent().guest, Va::new(at)).expect("読める番地")
}

pub(in crate::d3d8) fn put(world: &mut World<Face>, at: u32, words: &[u32]) {
    write_words(&mut world.lent().guest, Va::new(at), words).expect("書ける番地");
}

/// テクスチャの 0 番の面の書き換えた所と、写し。
fn kept(world: &mut World<Face>) -> (Vec<Area>, bool) {
    let Some(object) = world.objects.get_mut(&TEXTURE.0) else {
        return (Vec::new(), false);
    };
    let marks = object.kind.marks().and_then(|marks| marks.first()).map(|dirty| dirty.parts().to_vec());
    let seen = object.kind.latch(Some(0)).is_some_and(|found| found.seen.is_some());
    (marks.unwrap_or_default(), seen)
}

pub(in crate::d3d8) fn answer(value: Result<Answer, Halt>) -> u32 {
    value.expect("答える").value
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_lock_answers_where_the_part_starts(left in 0u32..SIDE, top in 0u32..SIDE) {
        let mut world = world(Layout::Flat, POOL_MANAGED);
        put(&mut world, PART, &[left, top, SIDE, SIDE]);
        prop_assert_eq!(answer(lock_texture(world.lent(), (TEXTURE, Index(0), Va::new(OUT), Va::new(PART), Flags(0)))), D3D_OK);
        let written: [u32; 2] = read(&mut world, OUT);
        let pitch = SIDE.wrapping_mul(4);
        prop_assert_eq!(written, [pitch, PIXELS.wrapping_add(top.wrapping_mul(pitch)).wrapping_add(left.wrapping_mul(4))]);
        put(&mut world, OUT, &[7, 7]);
        prop_assert_eq!(answer(lock_texture(world.lent(), (TEXTURE, Index(0), Va::new(OUT), Va::new(0), Flags(0)))), INVALIDCALL);
        let written: [u32; 2] = read(&mut world, OUT);
        prop_assert_eq!(written, [7, 7]);
    }

    #[test]
    fn a_surface_wants_a_lock_before_unlocking(pool in POOL_DEFAULT..=POOL_MANAGED) {
        let mut world = world(Layout::Flat, pool);
        prop_assert_eq!(answer(unlock_surface(world.lent(), (SURFACE,))), INVALIDCALL);
        prop_assert_eq!(answer(lock_surface(world.lent(), (SURFACE, Va::new(OUT), Va::new(0), Flags(0)))), D3D_OK);
        put(&mut world, OUT, &[7, 7]);
        prop_assert_eq!(answer(lock_surface(world.lent(), (SURFACE, Va::new(OUT), Va::new(0), Flags(0)))), INVALIDCALL);
        let written: [u32; 2] = read(&mut world, OUT);
        prop_assert_eq!(written, [0, 0]);
        prop_assert_eq!(answer(unlock_surface(world.lent(), (SURFACE,))), D3D_OK);
    }

    #[test]
    fn a_level_object_locks_its_texture(flags in prop_oneof![Just(0u32), Just(LOCK_READONLY)], pool in POOL_DEFAULT..=POOL_SYSTEMMEM) {
        let mut world = world(Layout::Flat, pool);
        prop_assert_eq!(answer(lock_surface(world.lent(), (LEVEL, Va::new(OUT), Va::new(0), Flags(flags)))), D3D_OK);
        prop_assert_eq!(kept(&mut world).1, flags == LOCK_READONLY || pool == POOL_MANAGED);
        prop_assert_eq!(answer(unlock_texture(world.lent(), (TEXTURE, Index(0)))), D3D_OK);
        prop_assert_eq!(answer(unlock_surface(world.lent(), (LEVEL,))), D3D_OK);
    }

    #[test]
    fn only_copied_first_levels_are_marked(pool in POOL_DEFAULT..=POOL_SYSTEMMEM, right in 1u32..=SIDE) {
        let mut world = world(Layout::Flat, pool);
        put(&mut world, PART, &[0, 0, right, SIDE]);
        lock_texture(world.lent(), (TEXTURE, Index(0), Va::new(OUT), Va::new(PART), Flags(0))).expect("Lock");
        let marked = if pool == POOL_DEFAULT { Vec::new() } else { vec![Area { rect: Rect { left: 0, top: 0, right, bottom: SIDE }, front: 0, back: 1 }] };
        prop_assert_eq!(kept(&mut world).0, marked);
        unlock_texture(world.lent(), (TEXTURE, Index(0))).expect("Unlock");
    }

    #[test]
    fn an_outside_part_is_not_marked(over in 1u32..100) {
        let mut world = world(Layout::Flat, POOL_SYSTEMMEM);
        put(&mut world, PART, &[0, 0, SIDE.wrapping_add(over), SIDE]);
        prop_assert_eq!(answer(add_dirty_rect(world.lent(), (TEXTURE, Va::new(PART)))), INVALIDCALL);
        prop_assert_eq!(kept(&mut world), (Vec::new(), true));
        prop_assert_eq!(answer(add_dirty_rect(world.lent(), (TEXTURE, Va::new(0)))), D3D_OK);
        prop_assert_eq!(kept(&mut world).0.len(), 1);
        prop_assert!(!kept(&mut world).1);
    }

    #[test]
    fn a_missing_face_is_invalid(face in 6u32..100) {
        let mut world = world(Layout::Cube, POOL_MANAGED);
        prop_assert_eq!(answer(lock_cube(world.lent(), (TEXTURE, ValueType(face), Index(0), Va::new(OUT), Va::new(0), Flags(0)))), INVALIDCALL);
        prop_assert_eq!(answer(unlock_cube(world.lent(), (TEXTURE, ValueType(face), Index(0)))), INVALIDCALL);
        prop_assert_eq!(answer(add_dirty_cube(world.lent(), (TEXTURE, ValueType(face), Va::new(0)))), INVALIDCALL);
        prop_assert_eq!(answer(lock_cube(world.lent(), (TEXTURE, ValueType(5), Index(0), Va::new(OUT), Va::new(0), Flags(0)))), D3D_OK);
        prop_assert_eq!(answer(unlock_cube(world.lent(), (TEXTURE, ValueType(5), Index(0)))), D3D_OK);
    }

    #[test]
    fn only_a_texture_has_levels(level in 1u32..100) {
        let mut world = world(Layout::Flat, POOL_MANAGED);
        prop_assert_eq!(unlock_texture(world.lent(), (SURFACE, Index(0))), Err(not_object()));
        prop_assert_eq!(unlock_texture(world.lent(), (TEXTURE, Index(level))), Err(no_level()));
    }
}
