//! 装置と装置の文脈の設定の方法が借りる状態。

use sake_d2d1_core::lists::recording;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::settings::{Context, Device, Devices, Settings};

use super::D2d1;
use super::object::{Object, Thing};

impl Devices for D2d1 {
    fn device(&mut self, at: u32) -> Option<Device<'_>> {
        let Some(Object::Device(device)) = self.objects.kind_mut(at) else { return None };
        Some(Device { memory: &mut device.memory, priority: &mut device.priority, glyph_memory: &mut device.glyph_memory })
    }

    fn context(&mut self, at: u32) -> Option<Context<'_>> {
        let Some(Object::Owned(owner, Thing::Target(target))) = self.objects.kind_mut(at) else { return None };
        Some(Context { owner: *owner, bitmap: target.place.bitmap().or(recording(target)), modes: &mut target.modes, controls: &mut target.controls })
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Settings)]
pub(super) fn settings<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Settings<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Settings { devices: dll, guest: Guest::new(env, process) }
}
