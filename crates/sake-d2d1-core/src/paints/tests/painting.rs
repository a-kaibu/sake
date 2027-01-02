//! 描き方の試験の世界の、物を引く方法。

use super::*;

impl Painting for World {
    fn output(&self, at: u32) -> Option<Effect> {
        if at == OUTPUT.0 { self.effect } else { None }
    }

    fn colored(&self, brush: u32) -> Result<Pixel, D2d1Case> {
        if brush == BRUSH.0 { Ok(blend::solid([Real::ONE; 4], Real::ONE)) } else { Err(D2d1Case::UnmeasuredList) }
    }

    fn tint(&self, brush: u32) -> Result<Tint, D2d1Case> {
        if brush == BRUSH.0 { Ok(Tint { color: [Real::ONE; 4], opacity: Real::ONE }) } else { Err(D2d1Case::UnmeasuredMask) }
    }

    fn device_of(&self, at: u32) -> Option<u32> {
        ((1..=5).contains(&at) || at == OUTPUT.0).then_some(if at == FOREIGN.0 { 11 } else { 10 })
    }

    fn surfaced(&mut self, _: ComObject, _: u32) -> Result<bool, D2d1Case> {
        Ok(false)
    }

    fn forget(&mut self) {}

    fn brush_fault(&self, brush: u32) -> Result<Option<u32>, D2d1Case> {
        Ok((brush == FAULTY.0).then_some(FAULT))
    }

    fn figure(&self, at: u32) -> Result<(u32, Option<Figure>), D2d1Case> {
        let figure = Figure::of(Outline::rectangle([Real::ZERO, Real::ZERO, Real::from_int(8), Real::from_int(8)]));
        match at {
            6 => Ok((1, Some(figure))),
            7 => Ok((2, Some(figure))),
            8 => Ok((1, None)),
            _ => Err(D2d1Case::NotObject),
        }
    }

    fn stroke(&self, at: u32) -> Result<(u32, Stroke), D2d1Case> {
        match at {
            9 => Ok((1, Stroke::new([0; 7], Vec::new()))),
            10 => Ok((2, Stroke::new([0; 7], Vec::new()))),
            _ => Err(D2d1Case::NotObject),
        }
    }

    fn inked(&self, brush: u32, _canvas: &Canvas, placed: Vec<Placed>) -> Result<Vec<Step>, D2d1Case> {
        if brush != BRUSH.0 {
            return Err(D2d1Case::NotObject);
        }
        Ok(placed.into_iter().map(|placed| Step::Fill(placed, Box::new(Source::Solid(blend::solid([Real::ONE; 4], Real::ONE))))).collect())
    }

    fn undrawable(&self, _: u32) -> bool {
        false
    }

    fn pictured(&self, bitmap: u32) -> Result<(&Image, [Real; 2]), D2d1Case> {
        if bitmap != BRUSH.0 {
            return Err(D2d1Case::NotObject);
        }
        Ok((&self.image, [Real::ONE; 2]))
    }

    fn layer(&self, at: u32) -> Result<(), D2d1Case> {
        if at == LAYER.0 { Ok(()) } else { Err(D2d1Case::NotObject) }
    }

    fn renderer(&self, at: u32) -> Result<Renderer, D2d1Case> {
        if at == WRITER.0 { Ok(Renderer { target: TARGET.0, brush: BRUSH.0 }) } else { Err(D2d1Case::NotObject) }
    }

    fn flat(&self, brush: u32) -> Result<[Real; 2], D2d1Case> {
        if brush == BRUSH.0 { Ok([Real::ONE; 2]) } else { Err(D2d1Case::UnmeasuredLayer) }
    }
}
