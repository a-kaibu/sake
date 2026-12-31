//! 描画先の状態の方法 ([`sake_d2d1_core::drawing`]) の借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::drawing::{Drawing, Facts, Targets};
use sake_d2d1_core::state::State;
use sake_vector::real::Real;

use crate::d2d1::D2d1;
use crate::d2d1::object::{Object, Thing};
use crate::d2d1::target::{Place, Target};

/// 番地 `at` の描画先。
fn held(dll: &mut D2d1, at: u32) -> Option<&mut Target> {
    match dll.objects.kind_mut(at) {
        Some(Object::Owned(_, Thing::Target(target))) => Some(target),
        _ => None,
    }
}

impl Targets for D2d1 {
    fn facts(&self, at: u32) -> Option<Facts> {
        let Some(Object::Owned(_, Thing::Target(target))) = self.objects.kind_ref(at) else { return None };
        let kind = match target.place {
            Place::Window { kind, .. } | Place::Dc { kind, .. } => Some(kind),
            Place::Bitmap(_) | Place::Context | Place::Recording(_) | Place::Bound(_) | Place::Wic { .. } => None,
        };
        let endless = matches!(target.place, Place::Recording(_));
        Some(Facts { kind, format: target.format, pixels: target.pixels, dots: target.dots, endless })
    }

    fn state(&mut self, at: u32) -> Option<&mut State> {
        held(self, at).map(|target| &mut target.state)
    }

    fn dots(&mut self, at: u32) -> Option<&mut [Real; 2]> {
        held(self, at).map(|target| &mut target.dots)
    }
}

/// 描画先の状態の方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Drawing)]
pub(in crate::d2d1) fn drawing<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Drawing<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Drawing { targets: dll, guest: Guest::new(env, process) }
}
