//! 領域の塗り (GdipFillRegion)。
//!
//! 領域は縁を滑らかにする設定によらず滑らかにせず塗る。回転の無い変換の下では長方形の塗りと同じ画素で、回転の下では
//! 画素が違う (guest/gdipfrg.golden)。

use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::{everywhere, reach};
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::region::Region;
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{GpBrush, GpGraphics, GpRegion};
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::held;
use crate::paint::calls::{Order, drawing};
use crate::paint::shaped::{Prepared, prepared};
use crate::paint::{Drawn, State, cover_with};

/// 縁を滑らかにしない設定。
const ALIASED: u32 = 3;

/// 領域を塗る呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filling {
    /// 描く先。
    graphics: u32,
    /// 筆。
    brush: u32,
    /// 領域。
    region: u32,
}

impl Filling {
    /// 領域を塗る。
    ///
    /// # 契約
    /// - 拒む: [`GdiplusCase::RegionFill`] の形
    /// - 後: 描く先か筆か領域が NULL なら InvalidParameter @test(sake::guests gdipfrg::the_default_host_matches_windows)
    pub(crate) fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        let Prepared { graphics, brush, mut canvas } = match prepared(state, (self.graphics, self.brush))? {
            Ok(found) => found,
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let region = match held(state.regions, self.region)? {
            Ok(region) => region.clone(),
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let refused = || Halt::Refused(GdiplusCase::RegionFill.into());
        let Brush::Solid { color } = brush else { return Err(refused()) };
        let place = match region {
            Region::Everything => everywhere(canvas.size),
            Region::Rect(rect @ [_, _, width, height]) => {
                if !(Real::ZERO.below(width) && Real::ZERO.below(height) && graphics.page.dots().equals(Real::ONE)) {
                    return Err(refused());
                }
                let world = graphics.drawing();
                let placed = Matrix::placed(rect, &world).ok_or_else(refused)?;
                canvas.gdi_fill = color >> 24 == 0xff && world.is_identity() && Compose::of(graphics.mode) == Compose::Over;
                reach(PerUnit(Real::ONE).scaled(placed), ALIASED, canvas.size)
            }
            Region::Rects(_) => return Err(refused()),
        };
        canvas.held.smoothing = ALIASED;
        cover_with(state, &canvas, &brush, place)
    }
}

drawing! {
    /// `GdipFillRegion(描く先, 筆, 領域)`。
    ///
    /// # 契約
    /// - 後: [`Filling::run`] の答え。描く先か筆か領域が NULL なら InvalidParameter @test(sake::guests gdipfrg::the_default_host_matches_windows)
    FillRegion((GpGraphics, GpBrush, GpRegion)) = |_, (graphics, brush, region)| {
        if graphics.0 == 0 || brush.0 == 0 || region.0 == 0 {
            return Ok(Err(Status::InvalidParameter));
        }
        Ok(Ok(Order::Region(Filling { graphics: graphics.0, brush: brush.0, region: region.0 })))
    }
}
