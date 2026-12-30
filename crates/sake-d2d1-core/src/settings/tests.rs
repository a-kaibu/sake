use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::tests::{process, put as place, words as read};

/// 番地 1 は装置、2 は描画先。
struct Held {
    memory: u64,
    priority: u32,
    glyph_memory: u64,
    bitmap: Option<u32>,
    modes: Modes,
    controls: Controls,
    added: Vec<u32>,
}

impl References for Held {
    fn add_ref(&mut self, at: u32) -> Result<(), Halt> {
        self.added.push(at);
        Ok(())
    }
}

impl Devices for Held {
    fn device(&mut self, at: u32) -> Option<Device<'_>> {
        (at == 1).then_some(Device { memory: &mut self.memory, priority: &mut self.priority, glyph_memory: &mut self.glyph_memory })
    }

    fn context(&mut self, at: u32) -> Option<Context<'_>> {
        (at == 2).then_some(Context { owner: 1, bitmap: self.bitmap, modes: &mut self.modes, controls: &mut self.controls })
    }
}

struct World {
    held: Held,
    memory: BTreeMap<u32, u8>,
}

fn world(bitmap: Option<u32>) -> World {
    let held = Held { memory: 0, priority: 0, glyph_memory: 0, bitmap, modes: Modes::PLAIN, controls: Controls::FIRST, added: Vec::new() };
    World { held, memory: (0x100..0x140).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn settings(&mut self) -> Settings<'_> {
        Settings { devices: &mut self.held, guest: Guest::new(&mut self.memory, process()) }
    }
}

const DONE: Result<Answer, Halt> = Ok(Answer::new(0));

proptest! {
    #[test]
    fn devices_keep_their_settings(low in any::<u32>(), first in any::<u64>(), second in any::<u64>()) {
        let mut world = world(None);
        let this = ComObject(1);
        prop_assert_eq!(set_maximum_texture_memory(world.settings(), (this, LargeInteger(first))), DONE);
        prop_assert_eq!(set_glyph_memory(world.settings(), (this, LargeInteger(second))), DONE);
        prop_assert_eq!(get_maximum_texture_memory(world.settings(), (this,)), Ok(Answer::wide(None, first)));
        prop_assert_eq!(get_glyph_memory(world.settings(), (this,)), Ok(Answer::wide(None, second)));
        prop_assert_eq!(set_rendering_priority(world.settings(), (this, EnumNumber(low))), DONE);
        prop_assert_eq!(get_rendering_priority(world.settings(), (this,)), Ok(Answer::new(low)));
        prop_assert_eq!(clear_resources(world.settings(), (this, Millis(low))), DONE);
        prop_assert!(clear_resources(world.settings(), (ComObject(2), Millis(0))).is_err());
    }

    #[test]
    fn contexts_answer_their_values(number in 0u32..20, asked in any::<[u32; 3]>()) {
        let mut world = world(None);
        let this = ComObject(2);
        let value = EnumNumber(number);
        prop_assert_eq!(is_dxgi_format_supported(world.settings(), (this, value)), Ok(Answer::new(u32::from(format_supported(number)))));
        prop_assert_eq!(is_buffer_precision_supported(world.settings(), (this, value)), Ok(Answer::new(u32::from(precision_supported(number)))));
        prop_assert_eq!(set_primitive_blend(world.settings(), (this, value)), DONE);
        prop_assert_eq!(get_primitive_blend(world.settings(), (this,)), Ok(Answer::new(Modes::PLAIN.blending(number).numbers()[0])));
        prop_assert_eq!(set_unit_mode(world.settings(), (this, value)), DONE);
        prop_assert_eq!(get_unit_mode(world.settings(), (this,)), Ok(Answer::new(Modes::PLAIN.measuring(number).numbers()[1])));
        place(&mut world.memory, 0x100, &asked);
        prop_assert_eq!(set_rendering_controls(world.settings(), (this, Va::new(0x100))), DONE);
        let [precision, width, height] = asked;
        let kept = Controls::FIRST.set(Controls { precision, width, height });
        prop_assert_eq!(get_rendering_controls(world.settings(), (this, Va::new(0x120))), DONE);
        prop_assert_eq!(read(&mut world.memory, 0x120, 3), vec![kept.precision, kept.width, kept.height]);
        prop_assert!(set_rendering_controls(world.settings(), (this, Va::new(0))).is_err());
        prop_assert!(get_unit_mode(world.settings(), (ComObject(1),)).is_err());
    }

    #[test]
    fn objects_are_handed(bitmap in prop::option::of(3u32..9)) {
        let mut world = world(bitmap);
        let this = ComObject(2);
        prop_assert_eq!(get_device(world.settings(), (this, Va::new(0x100))), DONE);
        prop_assert_eq!(get_target(world.settings(), (this, Va::new(0x104))), DONE);
        prop_assert_eq!(read(&mut world.memory, 0x100, 2), vec![1, bitmap.into_iter().next().into_iter().sum()]);
        prop_assert_eq!(&world.held.added, &[Some(1), bitmap].into_iter().flatten().collect::<Vec<u32>>());
        prop_assert!(get_device(world.settings(), (this, Va::new(0))).is_err());
        prop_assert!(get_target(world.settings(), (ComObject(1), Va::new(0x100))).is_err());
    }
}
