//! `GdipFillEllipse`・`GdipFillEllipseI`。

use sake_geom::FillRule;
use sake_gdiplus_rules::path::ellipse_points;
use sake_gdiplus_rules::stroke::figures;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, Extent, GpBrush, GpGraphics};
use sake_winapi::step::Halt;

use crate::paint::calls::{Order, drawing};
use crate::paint::shaped::{device, shaped};
use crate::paint::{Drawn, State};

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
        shaped(state, (self.graphics, self.brush), |world, dots, smoothing| {
            let nodes = ellipse_points(self.rect).into_iter().enumerate().map(|(index, at)| (device(world, dots, at), if index == 0 { 0 } else { 3 }));
            figures(&nodes.collect::<Vec<_>>(), FillRule::Alternate, smoothing)
        })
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
