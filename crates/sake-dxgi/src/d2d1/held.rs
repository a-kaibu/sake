//! 物の持ち主と相手を尋ねる方法が借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::held::{Backing, Held, Owners, Painted};

use super::D2d1;
use super::object::{Object, Thing};
use super::target::{Place, Target};

impl D2d1 {
    /// 番地 `at` の描画先。
    fn held_target(&self, at: u32) -> Option<&Target> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Target(target))) => Some(target),
            _ => None,
        }
    }
}

impl Owners for D2d1 {
    fn factory(&self, at: u32) -> Option<u32> {
        let owner = match self.objects.kind_ref(at) {
            Some(Object::Owned(device, _)) => self.objects.kind_ref(*device),
            held => held,
        };
        match owner {
            Some(Object::Made(factory, _)) => Some(*factory),
            Some(Object::Device(device)) => Some(device.factory),
            Some(Object::Factory | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_)) | None => None,
        }
    }

    fn bitmap_options(&self, at: u32) -> Option<Backing<u32>> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Bitmap(bitmap))) => Some(match bitmap.options {
                Some(options) => Backing::Surface(options),
                None => Backing::Own,
            }),
            Some(Object::Owned(_, Thing::Shared(shared))) => Some(Backing::Surface(shared.options)),
            _ => None,
        }
    }

    fn window(&self, at: u32) -> Option<u32> {
        match self.held_target(at)?.place {
            Place::Window { hwnd, .. } => Some(hwnd),
            Place::Bitmap(_) | Place::Context | Place::Recording(_) | Place::Bound(_) | Place::Dc { .. } | Place::Wic { .. } => None,
        }
    }

    fn target_bitmap(&self, at: u32) -> Option<u32> {
        match self.held_target(at)?.place {
            Place::Bitmap(bitmap) => Some(bitmap),
            Place::Window { .. } | Place::Context | Place::Recording(_) | Place::Bound(_) | Place::Dc { .. } | Place::Wic { .. } => None,
        }
    }

    fn brush_bitmap(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::BitmapBrush(brush))) => Some(brush.bitmap),
            _ => None,
        }
    }

    fn painted(&self, at: u32) -> Option<Painted> {
        let Some(Object::Renderer(painter)) = self.objects.kind_ref(at) else { return None };
        let target = self.held_target(painter.target)?;
        Some(Painted { unsnapped: painter.unsnapped, matrix: target.state.matrix, dots: target.drawing_dots() })
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Held)]
pub(super) fn held<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Held<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Held { owners: dll, guest: Guest::new(env, process) }
}
