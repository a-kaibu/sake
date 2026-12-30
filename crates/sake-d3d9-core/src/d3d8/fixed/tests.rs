//! 固定の計算の状態の方法を、装置 1 つの世界で動かす。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::d3d8::chain::Chain;
use crate::d3d8::cursor::CursorHandle;
use crate::d3d8::drawing::Sight;
use crate::d3d8::block::Block;
use crate::d3d8::bound::Binding;
use crate::d3d8::image::Shape;
use crate::d3d8::shader::VertexShader;
use crate::common::table::Object;
use crate::common::{DEFAULT_LIGHT, LIGHT, LIGHT_ON};

/// 装置の番地。
pub(crate) const DEVICE: ComObject = ComObject(1);

/// ゲストのメモリの番地と長さ。
pub(crate) const AT: u32 = 0x1000;
const LENGTH: usize = 0x800;

/// 描く先の大きさ。
const EXTENT: Extent = Extent { width: 32, height: 24 };

/// 装置の持ち物。
#[derive(Default)]
pub(crate) struct Unit {
    state: State,
    clip: [u32; 2],
    palettes: BTreeMap<u32, Vec<u32>>,
    gamma: Option<Vec<u8>>,
    vertex: BTreeMap<u32, VertexShader>,
    pixel: BTreeMap<u32, Vec<u32>>,
    drawing: bool,
    blocks: BTreeMap<u32, Block>,
    target: u32,
    depth: Option<u32>,
    pub(crate) lost: bool,
    pub(crate) cursor: Option<CursorHandle>,
    pub(crate) chain: Chain,
}

/// 装置 1 つか、装置でないもの。
pub(crate) enum Thing {
    Device(Box<Unit>),
    /// 装置に据えられる物。
    Held(Binding),
    /// 自分の中身を持つ面。
    Surface(Shape),
    Other,
}

impl Thing {
    /// 初めの装置。
    pub(crate) fn device() -> Thing {
        Thing::Device(Box::new(Unit { target: TARGET, depth: Some(DEPTH), ..Unit::default() }))
    }
}

impl Thing {
    /// 装置なら、描画の読むもの。
    pub(crate) fn sight(&self) -> Option<Sight<'_>> {
        let Thing::Device(unit) = self else { return None };
        Some(Sight { state: &unit.state, palettes: &unit.palettes, vertex_shaders: &unit.vertex, pixel_shaders: &unit.pixel, target: unit.target, depth: unit.depth })
    }
}

impl Deviced for Thing {
    fn device(&mut self) -> Option<Parts<'_>> {
        match self {
            Thing::Device(unit) => {
                let Unit { state, clip, palettes, gamma, vertex, pixel, drawing, blocks, target, depth, lost, cursor, chain: _ } = &mut **unit;
                Some(Parts { state, clip_status: clip, palettes, vertex_shaders: vertex, pixel_shaders: pixel, gamma, target, depth, factory: FACTORY, creation: CREATION, drawing, blocks, lost: *lost, cursor })
            }
            Thing::Held(_) | Thing::Surface(_) | Thing::Other => None,
        }
    }

    fn extent(_: &Table<Self>, at: u32) -> Option<Extent> {
        (at == TARGET).then_some(EXTENT)
    }
}

/// 描く先の番地。
pub(crate) const TARGET: u32 = 9;
/// 深度の面の番地。
pub(crate) const DEPTH: u32 = 10;
/// 装置を作った物の番地。
pub(crate) const FACTORY: u32 = 11;
/// 装置を作った引数。
pub(crate) const CREATION: [u32; 4] = [0, 1, 7, 0x40];

/// 表と、ゲストのメモリ。
pub(crate) struct World {
    pub(crate) objects: Table<Thing>,
    env: BTreeMap<u32, u8>,
}

impl World {
    pub(crate) fn new() -> World {
        let device = Thing::device();
        let objects = [(DEVICE.0, Object::new(1, None, device)), (TARGET, Object::new(1, None, Thing::Other))].into_iter().collect();
        World { objects, env: (AT..).take(LENGTH).map(|at| (at, 0)).collect() }
    }

    pub(crate) fn lent(&mut self) -> Devices<'_, Thing> {
        Devices { objects: &mut self.objects, guest: Guest::new(&mut self.env, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
    }

    pub(crate) fn put(&mut self, at: u32, words: &[u32]) {
        for (at, byte) in (at..).zip(words.iter().flat_map(|word| word.to_le_bytes())) {
            self.env.insert(at, byte);
        }
    }

    pub(crate) fn read<const N: usize>(&mut self, at: u32) -> [u32; N] {
        read_words(&mut self.lent().guest, Va::new(at)).expect("読める番地")
    }
}

/// 答えが D3D_OK。
pub(crate) fn ok() -> Result<Answer, Halt> {
    Ok(Answer::new(D3D_OK))
}

/// 答えが INVALIDCALL。
pub(crate) fn invalid() -> Result<Answer, Halt> {
    Ok(Answer::new(INVALIDCALL))
}

/// 小さな整数の行列。
fn matrix() -> impl Strategy<Value = [u32; 16]> {
    proptest::array::uniform16((-4i8..4).prop_map(|value| f32::from(value).to_bits()))
}

/// 出力の番地。
const OUT: u32 = AT.wrapping_add(0x400);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_transform_comes_back(given in matrix(), index in prop_oneof![Just(2u32), Just(3), 16u32..24, 256u32..512]) {
        let mut world = World::new();
        world.put(AT, &given);
        prop_assert_eq!(set_transform(world.lent(), (DEVICE, Index(index), Va::new(AT))), ok());
        prop_assert_eq!(get_transform(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<16>(OUT), given);
    }

    #[test]
    fn multiplying_keeps_the_order(first in matrix(), second in matrix()) {
        let mut world = World::new();
        world.put(AT, &first);
        world.put(AT.wrapping_add(64), &second);
        prop_assert_eq!(set_transform(world.lent(), (DEVICE, Index(2), Va::new(AT))), ok());
        prop_assert_eq!(multiply_transform(world.lent(), (DEVICE, Index(2), Va::new(AT.wrapping_add(64)))), ok());
        prop_assert_eq!(get_transform(world.lent(), (DEVICE, Index(2), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<16>(OUT), mat_mul(&second, &first));
    }

    #[test]
    fn the_other_values_come_back(material in proptest::array::uniform17(any::<u32>()), plane in any::<[u32; 4]>(), index in 0..PLANES, status in any::<[u32; 2]>()) {
        let mut world = World::new();
        world.put(AT, &material);
        world.put(AT.wrapping_add(0x100), &plane);
        world.put(AT.wrapping_add(0x200), &status);
        prop_assert_eq!(set_material(world.lent(), (DEVICE, Va::new(AT))), ok());
        prop_assert_eq!(set_clip_plane(world.lent(), (DEVICE, Index(index), Va::new(AT.wrapping_add(0x100)))), ok());
        prop_assert_eq!(set_clip_status(world.lent(), (DEVICE, Va::new(AT.wrapping_add(0x200)))), ok());
        prop_assert_eq!(get_material(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<17>(OUT), material);
        prop_assert_eq!(get_clip_plane(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<4>(OUT), plane);
        prop_assert_eq!(get_clip_status(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<2>(OUT), status);
    }

    #[test]
    fn a_new_light_is_off(light in any::<[u32; LIGHT]>(), index in any::<u32>()) {
        let mut world = World::new();
        world.put(AT, &light);
        prop_assert_eq!(set_light(world.lent(), (DEVICE, Index(index), Va::new(AT))), ok());
        prop_assert_eq!(get_light(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<LIGHT>(OUT), light);
        prop_assert_eq!(get_light_enable(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<1>(OUT), [0]);
        prop_assert_eq!(light_enable(world.lent(), (DEVICE, Index(index), Bool32(1))), ok());
        prop_assert_eq!(set_light(world.lent(), (DEVICE, Index(index), Va::new(AT))), ok());
        prop_assert_eq!(get_light_enable(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<1>(OUT), [LIGHT_ON]);
    }

    #[test]
    fn enabling_makes_a_default_light(enable in any::<u32>(), index in any::<u32>()) {
        let mut world = World::new();
        prop_assert_eq!(light_enable(world.lent(), (DEVICE, Index(index), Bool32(enable))), ok());
        prop_assert_eq!(get_light(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<LIGHT>(OUT), DEFAULT_LIGHT);
        prop_assert_eq!(get_light_enable(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<1>(OUT), [if enable == 0 { 0 } else { LIGHT_ON }]);
    }

    #[test]
    fn an_unset_light_is_invalid(index in any::<u32>()) {
        let mut world = World::new();
        world.put(OUT, &[7; LIGHT]);
        prop_assert_eq!(get_light(world.lent(), (DEVICE, Index(index), Va::new(OUT))), invalid());
        prop_assert_eq!(get_light_enable(world.lent(), (DEVICE, Index(index), Va::new(OUT))), invalid());
        prop_assert_eq!(world.read::<LIGHT>(OUT), [7; LIGHT]);
    }

    #[test]
    fn a_viewport_outside_the_target_is_invalid(x in 0u32..40, y in 0u32..40, width in 0u32..40, height in 0u32..40) {
        let mut world = World::new();
        let words = [x, y, width, height, 0, 1.0f32.to_bits()];
        world.put(AT, &words);
        let inside = x.saturating_add(width) <= EXTENT.width && y.saturating_add(height) <= EXTENT.height;
        prop_assert_eq!(set_viewport(world.lent(), (DEVICE, Va::new(AT))), if inside { ok() } else { invalid() });
        prop_assert_eq!(get_viewport(world.lent(), (DEVICE, Va::new(OUT))), if inside { ok() } else { invalid() });
        if inside {
            prop_assert_eq!(world.read::<6>(OUT), words);
        }
    }

    #[test]
    fn palettes_come_back(seed in any::<u32>(), index in any::<u32>()) {
        let mut world = World::new();
        let entries: [u32; 256] = std::array::from_fn(|at| seed.wrapping_add(u32::try_from(at).expect("256 までの番号")));
        world.put(AT, &entries);
        prop_assert_eq!(get_current_texture_palette(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<1>(OUT), [0xffff]);
        prop_assert_eq!(get_palette_entries(world.lent(), (DEVICE, Index(index), Va::new(OUT))), Err(refused(D3d8Case::PaletteUnset)));
        prop_assert_eq!(set_palette_entries(world.lent(), (DEVICE, Index(index), Va::new(AT))), ok());
        prop_assert_eq!(set_current_texture_palette(world.lent(), (DEVICE, Index(index))), ok());
        prop_assert_eq!(get_palette_entries(world.lent(), (DEVICE, Index(index), Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<256>(OUT), entries);
        prop_assert_eq!(get_current_texture_palette(world.lent(), (DEVICE, Va::new(OUT))), ok());
        prop_assert_eq!(world.read::<1>(OUT), [index]);
    }

    #[test]
    fn other_objects_stop(at in 2u32..1000) {
        let mut world = World::new();
        let other = ComObject(at);
        let stopped = Err(refused(D3d8Case::NotDirect3dObject));
        prop_assert_eq!(set_transform(world.lent(), (other, Index(2), Va::new(AT))), stopped);
        prop_assert_eq!(get_material(world.lent(), (other, Va::new(OUT))), stopped);
        prop_assert_eq!(get_clip_status(world.lent(), (other, Va::new(OUT))), stopped);
        prop_assert_eq!(set_viewport(world.lent(), (other, Va::new(AT))), stopped);
    }

    #[test]
    fn what_cannot_be_reached_stops(at in 0u32..0x100) {
        let mut world = World::new();
        prop_assert_eq!(set_material(world.lent(), (DEVICE, Va::new(at))), Err(refused(D3d8Case::UnreadableArgs)));
        prop_assert_eq!(set_transform(world.lent(), (DEVICE, Index(4), Va::new(at))), Err(refused(D3d8Case::StateNumber)));
        prop_assert_eq!(get_transform(world.lent(), (DEVICE, Index(4), Va::new(at))), invalid());
        prop_assert_eq!(get_transform(world.lent(), (DEVICE, Index(2), Va::new(at))), Err(refused(D3d8Case::UnwritableOut)));
        prop_assert_eq!(set_clip_plane(world.lent(), (DEVICE, Index(PLANES.wrapping_add(at)), Va::new(AT))), Err(refused(D3d8Case::PlaneIndex)));
        prop_assert_eq!(get_clip_plane(world.lent(), (DEVICE, Index(PLANES.wrapping_add(at)), Va::new(OUT))), Err(refused(D3d8Case::PlaneIndex)));
    }
}
