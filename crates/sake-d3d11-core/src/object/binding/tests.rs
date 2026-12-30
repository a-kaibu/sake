//! 段の口の操作の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Index};
use sake_winapi::guest::{Guest, Va};

use super::super::testing::{OUT, ROOM, contexts, memory, words};
use super::*;
use crate::describe::buffer;
use crate::faces::Face;
use crate::object::making::{Making, Which};
use crate::object::parts::{Memory, Shader, State};
use crate::pipeline::Slot;
use crate::resource::{BIND_SHADER, MISC_KEYED, Resource};
use crate::states::Class;
use crate::view::{Role, check};
use sake_raster::shading::contents::Contents;
use sake_winapi::step::{Operation, Step};

mod issuing;
mod mapping;
mod queries;

/// 直ちの文脈の面。
const CONTEXT: u32 = 0x4000;
/// 結び付ける物の面。
const BOUND: u32 = 0x5000;
/// 二つ目の物の面。
const OTHER: u32 = 0x6000;

struct World {
    objects: Objects<Kind>,
    context: Id,
    discarded: Option<Id>,
    mutexes: BTreeMap<Id, Mutex<Id, ThreadId>>,
}

impl World {
    fn new() -> Self {
        let (mut objects, context, _) = contexts(None);
        objects.show(context, Face::Main, CONTEXT).expect("文脈の面");
        World { objects, context, discarded: None, mutexes: BTreeMap::new() }
    }

    fn place(&mut self, kind: Kind, at: u32) -> Id {
        let id = self.objects.place(kind, Vec::new(), Vec::new()).expect("物");
        self.objects.show(id, Face::Main, at).expect("面");
        id
    }

    fn buffer(&mut self, at: u32, bind: u32, misc: u32) -> Id {
        let mut described: Resource<()> = buffer([256, 0, bind, 0, 0, 0]).expect("バッファ");
        described.misc = misc;
        self.place(Kind::Child(Child::Resource(Box::new(described.holding(Memory::Host(Contents::default()))))), at)
    }

    fn sampler(&mut self, at: u32) -> Id {
        let device = self.context;
        self.place(Kind::Child(Child::State(State { class: Class::Sampler, device, desc: Vec::new() })), at)
    }

    fn view<'a>(&'a mut self, memory: &'a mut BTreeMap<u32, u8>) -> Binding<'a> {
        Binding { objects: &mut self.objects, discarded: &mut self.discarded, mutexes: &self.mutexes, guest: Guest::sole(memory) }
    }

    fn at(&self, slot: Slot) -> Option<Id> {
        lookup::pipeline(&self.objects, self.context).expect("文脈").at(slot)
    }
}

/// 一つの口 `slot` への呼び出しの引数。並びは [`ROOM`] の一語。
fn one(slot: u32) -> (ComObject, Index, DataLength, Va) {
    (ComObject(CONTEXT), Index(slot), DataLength(1), Va::new(ROOM))
}

proptest! {
    #[test]
    fn a_buffer_is_held_while_bound(slot in 0u32..14) {
        let mut world = World::new();
        let held = world.buffer(BOUND, 4, 0);
        let mut bound = memory(BOUND);
        let done = SetConstantBuffers::<Vertex>::start(world.view(&mut bound), one(slot));
        let finished = matches!(done, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(world.at(Slot::Constants(Stage::Vertex, slot)), Some(held));
        let mut empty = memory(0);
        let done = SetConstantBuffers::<Vertex>::start(world.view(&mut empty), one(slot));
        let dropped = matches!(done, Ok(Step::Ask(Dropping(ref ids), Dropped)) if ids == &[held]);
        prop_assert!(dropped);
        prop_assert_eq!(world.at(Slot::Constants(Stage::Vertex, slot)), None);
    }

    #[test]
    fn a_range_that_cannot_be_shown_changes_nothing(slot in 0u32..14) {
        let mut world = World::new();
        world.buffer(BOUND, 4, 0);
        let mut bound = memory(BOUND);
        let (this, start, count, list) = one(slot);
        // 数の並びも面の番地の語を読むので、4096 個を越える。
        let done = SetConstantBuffers1::<Pixel>::start(world.view(&mut bound), (this, start, count, list, list, list));
        let finished = matches!(done, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(world.at(Slot::Constants(Stage::Pixel, slot)), None);
    }

    #[test]
    fn a_locked_out_buffer_is_not_bound(slot in 0u32..14) {
        let mut world = World::new();
        world.buffer(BOUND, 4, MISC_KEYED);
        let mut bound = memory(BOUND);
        let done = SetConstantBuffers::<Hull>::start(world.view(&mut bound), one(slot));
        let finished = matches!(done, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(world.at(Slot::Constants(Stage::Hull, slot)), None);
    }

    #[test]
    fn a_sampler_replaces_the_one_before(slot in 0u32..16) {
        let mut world = World::new();
        let first = world.sampler(BOUND);
        let second = world.sampler(OTHER);
        let mut memory_first = memory(BOUND);
        prop_assert!(SetSamplers::<Domain>::start(world.view(&mut memory_first), one(slot)).is_ok());
        let mut memory_second = memory(OTHER);
        let done = SetSamplers::<Domain>::start(world.view(&mut memory_second), one(slot));
        let dropped = matches!(done, Ok(Step::Ask(Dropping(ref ids), Dropped)) if ids == &[first]);
        prop_assert!(dropped);
        prop_assert_eq!(world.at(Slot::Sampler(Stage::Domain, slot)), Some(second));
    }

    #[test]
    fn a_readable_view_is_bound_as_a_shader_resource(slot in 0u32..128) {
        let mut world = World::new();
        let resource = world.buffer(OTHER, BIND_SHADER, 0);
        let holds: Resource<()> = buffer([256, 0, BIND_SHADER, 0, 0x40, 16]).expect("構造の並びのバッファ");
        let made = check(Role::Shader, resource, &holds, None).expect("全体の見え方");
        let view = world.place(Kind::Child(Child::View(made)), BOUND);
        let mut bound = memory(BOUND);
        let done = SetShaderResources::<Geometry>::start(world.view(&mut bound), one(slot));
        let finished = matches!(done, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(world.at(Slot::Resource(Stage::Geometry, slot)), Some(view));
    }

    #[test]
    fn getting_hands_out_each_bound_thing_in_order(address in 1u32..0xFFFF) {
        let mut world = World::new();
        let held = world.buffer(BOUND, 4, 0);
        let mut unused = memory(0);
        let context = world.context;
        let exchanged = lookup::pipeline_mut(world.view(&mut unused).objects, &mut None, context).expect("文脈").exchange(Slot::Constants(Stage::Compute, 1), Some(held));
        prop_assert_eq!(exchanged.held, Some(held));
        let mut memory = memory(0);
        let args = (ComObject(CONTEXT), Index(0), DataLength(2), Va::new(OUT), Va::new(OUT.wrapping_add(8)), Va::new(OUT.wrapping_add(16)));
        let asked = GetConstantBuffers1::<Compute>::start(world.view(&mut memory), args);
        let Ok(Step::Ask(Making { which: Which::Known(known), face: Face::Main, then: None }, next)) = asked else {
            return Err(TestCaseError::fail("面を頼む"));
        };
        prop_assert_eq!(known, held);
        let done = GetConstantBuffers1::<Compute>::resume(world.view(&mut memory), next, address);
        let finished = matches!(done, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(words(&memory), vec![0, address, 0, 0, 4096, 4096]);
    }

    #[test]
    fn a_blend_state_keeps_its_factor_and_mask(mask in any::<u32>()) {
        let mut world = World::new();
        let mut memory = memory(0);
        let done = SetBlendState::start(world.view(&mut memory), (ComObject(CONTEXT), ComObject(0), Va::new(0), Flags(mask)));
        let finished = matches!(done, Ok(Step::Done(_)));
        prop_assert!(finished);
        let asked = GetBlendState::start(world.view(&mut memory), (ComObject(CONTEXT), Va::new(0), Va::new(OUT), Va::new(OUT.wrapping_add(16))));
        let finished = matches!(asked, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(words(&memory), vec![0x3F80_0000, 0x3F80_0000, 0x3F80_0000, 0x3F80_0000, mask]);
    }

    #[test]
    fn a_shader_goes_only_to_its_own_stage(classes in 1u32..4) {
        let mut world = World::new();
        let made = world.place(Kind::Child(Child::Shader(Shader { stage: Stage::Vertex, code: None })), BOUND);
        let mut memory = memory(0);
        let args = (ComObject(CONTEXT), ComObject(BOUND), Va::new(0), DataLength(0));
        prop_assert!(SetShader::<Pixel>::start(world.view(&mut memory), args).is_err());
        prop_assert!(SetShader::<Vertex>::start(world.view(&mut memory), (args.0, args.1, args.2, DataLength(classes))).is_err());
        prop_assert!(SetShader::<Vertex>::start(world.view(&mut memory), args).is_ok());
        prop_assert_eq!(world.at(Slot::Shader(Stage::Vertex)), Some(made));
    }

    #[test]
    fn a_streamed_buffer_is_not_read(slot in 0u32..32) {
        let mut world = World::new();
        let held = world.buffer(BOUND, 0x11, 0);
        let mut bound = memory(BOUND);
        prop_assert!(SetStreamTargets::start(world.view(&mut bound), (ComObject(CONTEXT), DataLength(1), Va::new(ROOM), Va::new(0))).is_ok());
        let room = Va::new(ROOM);
        prop_assert!(SetVertexBuffers::start(world.view(&mut bound), (ComObject(CONTEXT), Index(slot), DataLength(1), room, room, room)).is_ok());
        prop_assert_eq!(world.at(Slot::Stream(0)), Some(held));
        prop_assert_eq!(world.at(Slot::Vertex(slot)), None);
        let strides = (ComObject(CONTEXT), Index(slot), DataLength(1), Va::new(0), Va::new(OUT), Va::new(0));
        prop_assert!(GetVertexBuffers::start(world.view(&mut bound), strides).is_ok());
        prop_assert_eq!(words(&bound), vec![BOUND]);
    }

    #[test]
    fn clearing_drops_everything_bound(slot in 0u32..14) {
        let mut world = World::new();
        let held = world.buffer(BOUND, 4, 0);
        let mut bound = memory(BOUND);
        prop_assert!(SetConstantBuffers::<Vertex>::start(world.view(&mut bound), one(slot)).is_ok());
        let done = ClearState::start(world.view(&mut bound), (ComObject(CONTEXT),));
        let dropped = matches!(done, Ok(Step::Ask(Dropping(ref ids), Dropped)) if ids == &[held]);
        prop_assert!(dropped);
        prop_assert_eq!(world.at(Slot::Constants(Stage::Vertex, slot)), None);
    }

    #[test]
    fn targets_are_handed_out_before_depth(count in 1u32..8) {
        let mut world = World::new();
        let held = world.buffer(BOUND, 4, 0);
        let context = world.context;
        let mut unused = memory(0);
        let exchanged = lookup::pipeline_mut(world.view(&mut unused).objects, &mut None, context).expect("文脈").exchange(Slot::Depth, Some(held));
        prop_assert_eq!(exchanged.held, Some(held));
        let mut memory = memory(0);
        let depth = Va::new(OUT.wrapping_add(64));
        let asked = GetRenderTargets::start(world.view(&mut memory), (ComObject(CONTEXT), DataLength(count), Va::new(OUT), depth));
        let Ok(Step::Ask(Making { which: Which::Known(known), face: Face::Main, then: None }, _)) = asked else {
            return Err(TestCaseError::fail("面を頼む"));
        };
        prop_assert_eq!(known, held);
        let zeros: Vec<u32> = (0..count).map(|_| 0).collect();
        prop_assert_eq!(words(&memory), zeros);
    }
}
