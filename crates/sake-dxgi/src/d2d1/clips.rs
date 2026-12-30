//! 切り抜きの方法が借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::canvases::clips::{Clipping, Targets};

use super::D2d1;
use super::object::{Object, Thing};
use super::target::Target;

impl Targets for D2d1 {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        let Some(Object::Owned(_, Thing::Target(target))) = self.objects.kind_mut(at) else { return None };
        Some(target)
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Clipping)]
pub(super) fn clipping<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Clipping<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Clipping { targets: dll, guest: Guest::new(env, process) }
}
