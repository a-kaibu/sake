//! ブラシとレイヤーの値の方法 ([`sake_d2d1_core::values`]) の借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};
use sake_d2d1_core::bbrush::BitmapBrush;
use sake_d2d1_core::values::{Brushes, Linear, Radial, Values};
use sake_vector::brush::Look;
use sake_vector::real::Real;

use crate::d2d1::cases::D2d1Case;

use super::radial::RadialBrush;
use super::{Linear as LinearBrush, Solid};
use crate::d2d1::D2d1;
use crate::d2d1::object::{Object, Thing};

impl D2d1 {
    /// 番地 `at` の装置の物。
    fn owned(&mut self, at: u32) -> Option<&mut Thing> {
        match self.objects.kind_mut(at) {
            Some(Object::Owned(_, thing)) => Some(thing),
            _ => None,
        }
    }
}

impl Brushes for D2d1 {
    fn look(&mut self, at: u32) -> Option<&mut Look> {
        match self.owned(at)? {
            Thing::Solid(Solid { look, .. }) | Thing::Linear(LinearBrush { look, .. }) | Thing::Radial(RadialBrush { look, .. }) | Thing::BitmapBrush(BitmapBrush { look, .. }) => Some(look),
            Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) => None,
        }
    }

    fn color(&mut self, at: u32) -> Option<&mut [Real; 4]> {
        let Thing::Solid(solid) = self.owned(at)? else { return None };
        Some(&mut solid.color)
    }

    fn linear(&mut self, at: u32) -> Option<Linear<'_>> {
        let Thing::Linear(LinearBrush { start, end, stops, .. }) = self.owned(at)? else { return None };
        Some(Linear { start, end, stops: *stops })
    }

    fn radial(&mut self, at: u32) -> Option<Radial<'_>> {
        let Thing::Radial(RadialBrush { center, offset, radius, stops, .. }) = self.owned(at)? else { return None };
        Some(Radial { center, offset, radius, stops: *stops })
    }

    fn layer(&self, at: u32) -> Option<[Real; 2]> {
        let Some(Object::Owned(_, Thing::Layer(size))) = self.objects.kind_ref(at) else { return None };
        Some(*size)
    }

    fn add_ref(&mut self, at: u32) -> Result<(), Halt> {
        self.objects.add_ref(at, Halt::Refused(D2d1Case::NotObject.into())).map(|_| ())
    }
}

/// 値の方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Values)]
pub(in crate::d2d1) fn values<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Values<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Values { brushes: dll, guest: Guest::new(env, process) }
}
