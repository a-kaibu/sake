//! 図形と描画の状態の値の方法が借りる状態。

use sake::win::ctx::Ctx;
use sake_d2d1_core::unknown::Counting;
use sake::win::step::{Guest, Halt};
use sake_d2d1_core::References;
use sake_d2d1_core::paints::Painting;
use sake_d2d1_core::figures::{Figure, Figures, Objects};

use sake_d2d1_core::state::Block;

use super::D2d1;
use super::cases::D2d1Case;
use super::object::{Body, Object};

impl References for D2d1 {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        self.objects.add_ref(at, Halt::Refused(D2d1Case::NotObject.into()))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Counting)]
pub fn counting<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Counting<'a> {
    Counting { objects: ctx.dll_mut() }
}

impl Objects for D2d1 {
    fn figure(&self, at: u32) -> Option<Figure<'_>> {
        let Some(Object::Made(_, body)) = self.objects.kind_ref(at) else { return None };
        match body {
            Body::Rectangle(values) => Some(Figure::Rectangle(values)),
            Body::Rounded(values) => Some(Figure::Rounded(values)),
            Body::Ellipse(values) => Some(Figure::Ellipse(values)),
            Body::Group(group) => Some(Figure::Group(group.mode, &group.sources)),
            Body::Transformed(source, matrix) => Some(Figure::Transformed(*source, matrix)),
            Body::Stroke(stroke) => Some(Figure::Stroke(stroke)),
            Body::Path(..) | Body::Block(..) => None,
        }
    }

    fn shape(&self, at: u32) -> Result<Option<sake_vector::figure::Figure>, D2d1Case> {
        Painting::figure(self, at).map(|(_, figure)| figure)
    }

    fn block(&mut self, at: u32) -> Option<&mut Block> {
        let Some(Object::Made(_, Body::Block(state, _))) = self.objects.kind_mut(at) else { return None };
        Some(state)
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Figures)]
pub(super) fn figures<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Figures<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Figures { objects: dll, guest: Guest::new(env, process) }
}
