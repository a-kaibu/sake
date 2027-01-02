//! 描画の設定と状態の控えを受け渡す方法が借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::handing::{Handing, Keeps};

use sake_d2d1_core::state::Block;

use super::D2d1;
use super::object::{Body, Object};

impl Keeps for D2d1 {
    fn block(&mut self, at: u32) -> Option<(&mut Block, &mut u32)> {
        let Some(Object::Made(_, Body::Block(state, params))) = self.objects.kind_mut(at) else { return None };
        Some((state, params))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Handing)]
pub fn handing<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Handing<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Handing { keeps: dll, guest: Guest::new(env, process) }
}
