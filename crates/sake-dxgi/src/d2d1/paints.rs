//! 塗りと線の描き方が借りる状態。

use sake_geom::FillRule;
use sake_vector::blend;
use sake_vector::image::Pixel;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::paints::{Painter, Painting, Renderer};
use sake_num::{Absent, OrAbsent as _};
use sake_vector::figure::{Figure, Outline};
use sake_vector::image::Image;
use sake_vector::real::Real;
use sake_vector::paint::{Canvas, Placed, Tint};
use sake_vector::queue::Step;
use sake_vector::stroke::Stroke;

use super::D2d1;
use super::cases::D2d1Case;
use super::object::{Body, Object, Thing, owned};
use sake_d2d1_core::effects::Effect;
use sake_d2d1_core::interfaces::Face;
use sake_winapi::args::ComObject;
use super::path::Path;

/// 番地 `at` の図形か線の書式。
fn body(dll: &D2d1, at: u32) -> Result<(u32, &Body), D2d1Case> {
    match dll.objects.kind_ref(at) {
        Some(Object::Made(factory, body)) => Ok((*factory, body)),
        Some(Object::Factory | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(D2d1Case::NotObject),
    }
}

impl Painting for D2d1 {
    fn device_of(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(device, _)) => Some(*device),
            Some(Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Renderer(_)) | None => None,
        }
    }

    fn surfaced(&mut self, this: ComObject, bitmap: u32) -> Result<bool, D2d1Case> {
        super::surface::readable(self, this.0, bitmap)
    }

    fn forget(&mut self) {
        self.snapshot.clear();
    }

    fn brush_fault(&self, brush: u32) -> Result<Option<u32>, D2d1Case> {
        super::brush::bitmap::fault(self, brush)
    }

    fn figure(&self, at: u32) -> Result<(u32, Option<Figure>), D2d1Case> {
        let factory = body(self, at)?.0;
        let mut waiting = vec![(at, Vec::new())];
        let (mut parts, mut rule) = (Vec::new(), None);
        while let Some((geometry, stages)) = waiting.pop() {
            let outline = match body(self, geometry)?.1 {
                Body::Rectangle(rect) => Outline::rectangle(*rect),
                Body::Rounded(rect) => Outline::rounded(*rect),
                Body::Ellipse(ellipse) => Outline::ellipse(*ellipse),
                Body::Path(Path::Closed(Some(_)), outline) => outline.clone(),
                Body::Path(..) => return Ok((factory, None)),
                Body::Transformed(source, matrix) => {
                    waiting.push((*source, core::iter::once(*matrix).chain(stages).collect()));
                    continue;
                }
                Body::Group(group) => {
                    rule = rule.or(FillRule::numbered(group.mode));
                    waiting.extend(group.sources.iter().rev().map(|source| (*source, stages.clone())));
                    continue;
                }
                Body::Stroke(_) | Body::Block(..) => return Err(D2d1Case::NotObject),
            };
            rule = rule.or(Some(outline.rule));
            parts.push((outline, stages));
        }
        Ok((factory, Some(Figure { parts, rule: rule.absent(Absent::Empty, FillRule::Alternate) })))
    }

    fn stroke(&self, at: u32) -> Result<(u32, Stroke), D2d1Case> {
        let (factory, body) = body(self, at)?;
        let Body::Stroke(stroke) = body else { return Err(D2d1Case::NotObject) };
        Ok((factory, stroke.clone()))
    }

    fn inked(&self, brush: u32, canvas: &Canvas, placed: Vec<Placed>) -> Result<Vec<Step>, D2d1Case> {
        super::draw::inked(self, brush, (canvas, placed))
    }

    fn output(&self, at: u32) -> Option<Effect> {
        if self.objects.face(at, Face::Output) != Some(at) {
            return None;
        }
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Effect(effect))) => Some(*effect),
            _ => None,
        }
    }

    fn undrawable(&self, bitmap: u32) -> bool {
        matches!(self.objects.kind_ref(bitmap), Some(Object::Owned(_, Thing::Bitmap(held))) if held.options == Some(sake_d2d1_core::surface::READBACK))
    }

    fn pictured(&self, bitmap: u32) -> Result<(&Image, [Real; 2]), D2d1Case> {
        let held = super::bitmap::drawn_from(self, bitmap)?;
        Ok((super::bitmap::pixels_of(self, held)?, held.scale))
    }

    fn colored(&self, brush: u32) -> Result<Pixel, D2d1Case> {
        match owned(self, brush)?.1 {
            Thing::Solid(solid) => Ok(blend::solid(solid.color, solid.look.opacity)),
            Thing::Target(_) | Thing::Bitmap(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => {
                Err(D2d1Case::UnmeasuredList)
            }
        }
    }

    fn tint(&self, brush: u32) -> Result<Tint, D2d1Case> {
        match owned(self, brush)?.1 {
            Thing::Solid(solid) => Ok(Tint { color: solid.color, opacity: solid.look.opacity }),
            Thing::Target(_) | Thing::Bitmap(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => {
                Err(D2d1Case::UnmeasuredMask)
            }
        }
    }

    fn layer(&self, at: u32) -> Result<(), D2d1Case> {
        match owned(self, at)?.1 {
            Thing::Layer(_) | Thing::List(_) => Ok(()),
            Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Effect(_) => Err(D2d1Case::NotObject),
        }
    }

    fn flat(&self, brush: u32) -> Result<[Real; 2], D2d1Case> {
        match owned(self, brush)?.1 {
            Thing::Solid(solid) => Ok([solid.color[3], solid.look.opacity]),
            Thing::Target(_) | Thing::Bitmap(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => Err(D2d1Case::UnmeasuredLayer),
        }
    }

    fn renderer(&self, at: u32) -> Result<Renderer, D2d1Case> {
        match self.objects.kind_ref(at) {
            Some(Object::Renderer(painter)) => Ok(Renderer { target: painter.target, brush: painter.brush }),
            Some(Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..)) | None => Err(D2d1Case::NotObject),
        }
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Painter)]
pub(super) fn painter<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Painter<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Painter { painting: dll, guest: Guest::new(env, process) }
}
