//! 道 (ID2D1PathGeometry) の口を開く方法と、口の方法が借りる状態。状態の規則は [`sake_vector::path`]。

use sake_d2d1_core::sink::{Paths, Sinks};
use super::D2d1;
use super::figure::Outline;
use super::object::{Body, Object};
use super::path::Path;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

impl Paths for D2d1 {
    fn opening(&mut self, at: u32) -> Option<&mut Path> {
        match self.objects.kind_mut(at) {
            Some(Object::Made(_, Body::Path(path, _))) => Some(path),
            _ => None,
        }
    }

    fn path(&self, at: u32) -> Option<&Path> {
        let Some(Object::Made(_, Body::Path(path, _))) = self.objects.kind_ref(at) else { return None };
        Some(path)
    }

    fn sink(&mut self, at: u32) -> Option<(&mut Path, &mut Outline)> {
        let Some(Object::Sink(path)) = self.objects.kind_ref(at) else { return None };
        let path = *path;
        let Some(Object::Made(_, Body::Path(path, outline))) = self.objects.kind_mut(path) else { return None };
        Some((path, outline))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Sinks)]
pub(super) fn sinks<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Sinks<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Sinks { paths: dll, guest: Guest::new(env, process) }
}
