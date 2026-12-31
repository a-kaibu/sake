//! `GdipFillEllipse`・`GdipFillEllipseI`。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::ellipse_points;
use sake_gdiplus_rules::stroke::curved;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, Extent, GpBrush, GpGraphics};
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::held;
use crate::paint::calls::{Order, drawing};
use crate::paint::{Canvas, Drawn, State, canvas_of, cover_with};

/// 塗る楕円。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ellipse {
    graphics: u32,
    brush: u32,
    /// 楕円を内接させる長方形の x, y, 幅, 高さ。
    rect: [Real; 4],
}

impl Ellipse {
    /// 楕円を塗る。
    pub(super) fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        let held_graphics = match held(state.image.graphics, self.graphics)? {
            Ok(found) => found.clone(),
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let brush = match held(state.brushes, self.brush)? {
            Ok(found) => found.clone(),
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let canvas = match canvas_of(state, &held_graphics)? {
            Ok(canvas) => canvas,
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let world = held_graphics.placing();
        let brush = if world.is_identity() { brush } else { brush.under(&world) };
        let dots = held_graphics.page.dots();
        let controls = ellipse_points(self.rect).map(|at| {
            let moved = world.point(at);
            Point { x: moved.x * dots, y: moved.y * dots }
        });
        let Some(place) = curved(&controls, held_graphics.smoothing) else { return Err(Halt::Refused(GdiplusCase::OddCorner.into())) };
        cover_with(state, &Canvas { gdi_fill: false, ..canvas }, &brush, place)
    }
}

drawing! {
    /// `GdipFillEllipse(描く先, 筆, 左, 上, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: 描く先か筆が NULL なら InvalidParameter。内接する楕円を塗る @test(sake::guests gdipelli::the_default_host_matches_windows)
    FillEllipse((GpGraphics, GpBrush, Real, Real, Real, Real)) = |_, (graphics, brush, x, y, width, height)| Ok(Ok(Order::Ellipse(Ellipse { graphics: graphics.0, brush: brush.0, rect: [x, y, width, height] })))
}

drawing! {
    /// `GdipFillEllipseI(描く先, 筆, 左, 上, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`FillEllipse`] の答え @test(sake::guests gdipelli::the_default_host_matches_windows)
    FillEllipseI((GpGraphics, GpBrush, Coord, Coord, Extent, Extent)) = |_, (graphics, brush, x, y, width, height)| Ok(Ok(Order::Ellipse(Ellipse { graphics: graphics.0, brush: brush.0, rect: [x.0, y.0, width.0, height.0].map(Real::from_int) })))
}
