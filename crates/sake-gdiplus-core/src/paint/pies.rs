//! `GdipDrawArc`・`GdipDrawPie`・`GdipFillPie` と整数の版。弧と扇形の道を作り、道の枠線と塗りと同じに描く。

use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::path::arc::Arc;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, Extent, GpBrush, GpGraphics, GpPen};

use crate::paint::calls::{Order, drawing};
use crate::paint::curves::curve;
use crate::paint::filled::Source;

/// 弧か扇形の道。長方形が空なら状態を返す。
fn made(rect: [Real; 4], (start, sweep): (Real, Real), add: fn(&mut Path, &Arc) -> Status) -> Result<Path, Status> {
    let mut path = Path::new(0);
    let status = add(&mut path, &Arc { rect, start, sweep });
    if status == Status::Ok { Ok(path) } else { Err(status) }
}

/// 道の枠線を引く呼び出し。
fn outline(graphics: u32, pen: u32, rect: [Real; 4], angles: (Real, Real), add: fn(&mut Path, &Arc) -> Status) -> Result<Order, Status> {
    let path = made(rect, angles, add)?;
    curve(graphics, pen, path.nodes.iter().map(|node| (node.at, node.kind)))
}

/// 扇形を塗る呼び出し。
fn fill(graphics: u32, brush: u32, rect: [Real; 4], angles: (Real, Real)) -> Result<Order, Status> {
    if graphics == 0 || brush == 0 {
        return Err(Status::InvalidParameter);
    }
    let path = made(rect, angles, Path::add_pie)?;
    Ok(Order::Path { graphics, brush, path: Source::made(&path) })
}

/// 整数の長方形。
fn whole_rect(x: Coord, y: Coord, width: Extent, height: Extent) -> [Real; 4] {
    [x.0, y.0, width.0, height.0].map(Real::from_int)
}

drawing! {
    /// `GdipDrawArc(描く先, ペン, 左, 上, 幅, 高さ, 始めの角, 回る角)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンが NULL、幅か高さが空なら InvalidParameter。他は弧の枠線 @test(sake::guests gdippie::the_default_host_matches_windows)
    DrawArc((GpGraphics, GpPen, Real, Real, Real, Real, Real, Real)) = |_, (graphics, pen, x, y, width, height, start, sweep)| Ok(outline(graphics.0, pen.0, [x, y, width, height], (start, sweep), Path::add_arc))
}

drawing! {
    /// `GdipDrawArcI`。[`DrawArc`] の、長方形が整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`DrawArc`] の答え @test(sake::guests gdippie::the_default_host_matches_windows)
    DrawArcI((GpGraphics, GpPen, Coord, Coord, Extent, Extent, Real, Real)) = |_, (graphics, pen, x, y, width, height, start, sweep)| Ok(outline(graphics.0, pen.0, whole_rect(x, y, width, height), (start, sweep), Path::add_arc))
}

drawing! {
    /// `GdipDrawPie(描く先, ペン, 左, 上, 幅, 高さ, 始めの角, 回る角)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンが NULL、幅か高さが空なら InvalidParameter。他は扇形の枠線 @test(sake::guests gdippie::the_default_host_matches_windows)
    DrawPie((GpGraphics, GpPen, Real, Real, Real, Real, Real, Real)) = |_, (graphics, pen, x, y, width, height, start, sweep)| Ok(outline(graphics.0, pen.0, [x, y, width, height], (start, sweep), Path::add_pie))
}

drawing! {
    /// `GdipDrawPieI`。[`DrawPie`] の、長方形が整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`DrawPie`] の答え @test(sake::guests gdippie::the_default_host_matches_windows)
    DrawPieI((GpGraphics, GpPen, Coord, Coord, Extent, Extent, Real, Real)) = |_, (graphics, pen, x, y, width, height, start, sweep)| Ok(outline(graphics.0, pen.0, whole_rect(x, y, width, height), (start, sweep), Path::add_pie))
}

drawing! {
    /// `GdipFillPie(描く先, 筆, 左, 上, 幅, 高さ, 始めの角, 回る角)`。
    ///
    /// # 契約
    /// - 後: 描く先か筆が NULL、幅か高さが空なら InvalidParameter。他は扇形の塗り @test(sake::guests gdippie::the_default_host_matches_windows)
    FillPie((GpGraphics, GpBrush, Real, Real, Real, Real, Real, Real)) = |_, (graphics, brush, x, y, width, height, start, sweep)| Ok(fill(graphics.0, brush.0, [x, y, width, height], (start, sweep)))
}

drawing! {
    /// `GdipFillPieI`。[`FillPie`] の、長方形が整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`FillPie`] の答え @test(sake::guests gdippie::the_default_host_matches_windows)
    FillPieI((GpGraphics, GpBrush, Coord, Coord, Extent, Extent, Real, Real)) = |_, (graphics, brush, x, y, width, height, start, sweep)| Ok(fill(graphics.0, brush.0, whole_rect(x, y, width, height), (start, sweep)))
}
