//! エフェクトの物を引く。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::effects::{Effect, Effects, Outputs, Tuning};
use sake_d2d1_core::interfaces::Face;

use super::D2d1;
use super::object::{Object, Thing};

impl Effects for D2d1 {
    fn effect(&mut self, at: u32) -> Option<&mut Effect> {
        let Some(Object::Owned(_, Thing::Effect(effect))) = self.objects.kind_mut(at) else { return None };
        Some(effect)
    }

    fn flooded(&mut self, at: u32) -> bool {
        self.objects.face(at, Face::Output) == Some(at) && matches!(self.effect(at), Some(Effect::Flood(_)))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Tuning)]
pub(super) fn tuning<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Tuning<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Tuning { effects: dll, guest: Guest::new(env, process) }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Outputs)]
pub(super) fn outputs<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Outputs<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Outputs { objects: dll, guest: Guest::new(env, process) }
}
