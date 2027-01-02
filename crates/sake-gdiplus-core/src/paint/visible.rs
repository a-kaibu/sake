//! 見える範囲の問い合わせ。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::clip::path::covered;
use sake_gdiplus_rules::clip::{Area, Block, bounds_of};
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::graphics::{Graphics, Settings};
use sake_gdiplus_rules::status::Status;
use sake_geom::FillRule;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, Extent, GpGraphics, GpPath};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{answer, held};
use crate::paint::{State, surface_of};

/// 描く先の見える画素 (切り抜きのうち絵の中の描いてよい所) と設定と描く変換。
struct Looked {
    area: Area,
    settings: Settings,
    drawing: Matrix,
}

/// 描く先 `graphics` の [`Looked`]。
fn looked(state: &State<'_>, graphics: u32) -> Result<Result<Looked, Status>, Halt> {
    let held_graphics: &Graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let (settings, drawing) = (held_graphics.settings(), held_graphics.drawing());
    Ok(surface_of(state, held_graphics)?.map(|surface| Looked { area: settings.seen().met(&surface), settings, drawing }))
}

/// `GdipGetVisibleClipBounds(描く先, 出力先)`。
///
/// # Errors
///
/// 借りられない描く先、回転か傾きのある変換、書けない出力先。
///
/// # 契約
/// - 拒む: 回転か傾きのある変換の下は `UnmeasuredClip`
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は見える範囲を四つの REAL で書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_surface_is_what_the_target_shows)
pub fn get_visible_clip_bounds(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (block, settings) = match looked(&state, graphics.0)?.map(|found| (found.area.bounds(), found.settings)) {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if settings.shifted() {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    let bounds = bounds_of(block, &settings.placing(), settings.page.dots()).ok_or_else(|| Halt::Refused(GdiplusCase::UnmeasuredClip.into()))?;
    state.image.guest.write(out, bounds.map(|value| value.bits().to_le_bytes()).as_flattened())?;
    Ok(answer(Status::Ok))
}

/// `GdipIsVisibleClipEmpty(描く先, 出力先)`。
///
/// # Errors
///
/// 借りられない描く先、書けない出力先。
///
/// # 契約
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は見える範囲が空なら 1、他は 0 を書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_surface_is_what_the_target_shows)
pub fn is_visible_clip_empty(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let empty = match looked(&state, graphics.0)? {
        Ok(found) => u32::from(found.area.is_empty()),
        Err(status) => return Ok(answer(status)),
    };
    state.image.guest.write(out, &empty.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// 尋ねた答えを BOOL で `out` に書く。
fn tell(state: &mut State<'_>, graphics: u32, out: Va, visible: impl FnOnce(&Looked) -> Result<bool, Halt>) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let found = match looked(state, graphics)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if found.settings.shifted() && !found.settings.seen().is_everything() {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    let visible = u32::from(visible(&found)?);
    state.image.guest.write(out, &visible.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// 点 `at` を装置の画素に移して、見えるかを `out` に書く。
fn point(mut state: State<'_>, graphics: GpGraphics, at: Point, out: Va) -> Result<Answer, Halt> {
    tell(&mut state, graphics.0, out, |Looked { area, settings, drawing }| {
        let (moved, dots) = (drawing.point(at), settings.page.dots());
        Ok(area.reaches(Block::under(Point { x: moved.x * dots, y: moved.y * dots })))
    })
}

/// 長方形 (x, y, 幅, 高さ) の画素のどれかが見えるかを `out` に書く。
///
/// 負の幅と高さは、恒等の変換と回った変換では空で、他の軸のそろった変換では向きを直して画素にする (guest/gdiphit.golden)。
fn rectangle(mut state: State<'_>, graphics: GpGraphics, rect: [Real; 4], out: Va) -> Result<Answer, Halt> {
    tell(&mut state, graphics.0, out, |&Looked { ref area, ref settings, drawing }| {
        let dots = settings.page.dots();
        let [_, _, wide, tall] = rect;
        let negative = wide.below(Real::ZERO) || tall.below(Real::ZERO);
        let Some([x, y, width, height]) = Matrix::placed(rect, &drawing) else { return if negative { Ok(false) } else { turned(area, rect, drawing, dots) } };
        let unit = dots.equals(Real::ONE);
        if negative && !unit {
            return Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into()));
        }
        if negative && drawing.is_identity() {
            return Ok(false);
        }
        let ends = |from: Real, size: Real| {
            let to = from + size;
            if size.below(Real::ZERO) { (to * dots, from * dots) } else { (from * dots, to * dots) }
        };
        let ((left, right), (top, bottom)) = (ends(x, width), ends(y, height));
        Ok(area.reaches(Block::covering([left, top, right, bottom])))
    })
}

/// 回った長方形は、四隅の道を塗る画素が見える画素と重なるかを見る (guest/gdiphit.golden)。
fn turned(area: &Area, [x, y, width, height]: [Real; 4], drawing: Matrix, dots: Real) -> Result<bool, Halt> {
    let (right, bottom) = (x + width, y + height);
    let nodes = [(x, y, 0), (right, y, 1), (right, bottom, 1), (x, bottom, 0x81)].map(|(x, y, kind)| {
        let moved = drawing.point(Point { x, y });
        (Point { x: moved.x * dots, y: moved.y * dots }, kind)
    });
    let painted = covered(&nodes, FillRule::Alternate).ok_or_else(|| Halt::Refused(GdiplusCase::UnmeasuredClip.into()))?;
    Ok(!painted.met(area).is_empty())
}

/// 道 `path` を塗る画素に点 `at` が乗るかを `out` に書く。`graphics` があれば、その変換で道と点を移す。
fn on_path(mut state: State<'_>, (path, graphics, out): (GpPath, GpGraphics, Va), at: Point) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (drawing, dots) = if graphics.0 == 0 {
        (Matrix::IDENTITY, Real::ONE)
    } else {
        match held(state.image.graphics, graphics.0)? {
            Ok(held_graphics) => (held_graphics.drawing(), held_graphics.settings().page.dots()),
            Err(status) => return Ok(answer(status)),
        }
    };
    let found = match held(state.paths, path.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let device = |at: Point| {
        let moved = drawing.point(at);
        Point { x: moved.x * dots, y: moved.y * dots }
    };
    let nodes: Vec<(Point, u8)> = found.nodes.iter().map(|node| (device(node.at), node.kind)).collect();
    let painted = FillRule::numbered(found.fill).and_then(|rule| covered(&nodes, rule));
    let painted = painted.ok_or_else(|| Halt::Refused(GdiplusCase::UnmeasuredClip.into()))?;
    let visible = u32::from(painted.reaches(Block::under(device(at))));
    state.image.guest.write(out, &visible.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipIsVisiblePathPoint(道, x, y, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、塗れない道は `UnmeasuredClip`
/// - 後: 道か出力先が NULL なら InvalidParameter、他は道を塗る画素に点が乗れば 1、他は 0 を書いて Ok @test(sake::guests gdippvis::the_default_host_matches_windows)
pub fn is_visible_path_point(state: State<'_>, (path, x, y, graphics, out): (GpPath, Real, Real, GpGraphics, Va)) -> Result<Answer, Halt> {
    on_path(state, (path, graphics, out), Point { x, y })
}

/// `GdipIsVisiblePathPointI(道, x, y, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`is_visible_path_point`] の拒むもの
/// - 後: 整数を REAL に直した [`is_visible_path_point`] の答え @test(sake::guests gdippvis::the_default_host_matches_windows)
pub fn is_visible_path_point_i(state: State<'_>, (path, x, y, graphics, out): (GpPath, Coord, Coord, GpGraphics, Va)) -> Result<Answer, Halt> {
    on_path(state, (path, graphics, out), Point { x: Real::from_int(x.0), y: Real::from_int(y.0) })
}

/// `GdipIsVisiblePoint(描く先, x, y, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、切り抜きのある半画素ずらす設定は `ShiftedPixels`
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は点の画素が見えれば 1、他は 0 を書いて Ok @test(sake::guests gdiphit::the_default_host_matches_windows)
pub fn is_visible_point(state: State<'_>, (graphics, x, y, out): (GpGraphics, Real, Real, Va)) -> Result<Answer, Halt> {
    point(state, graphics, Point { x, y }, out)
}

/// `GdipIsVisiblePointI(描く先, x, y, 出力先)`。
///
/// # 契約
/// - 拒む: [`is_visible_point`] の拒むもの
/// - 後: 整数を REAL に直した [`is_visible_point`] の答え @test(sake::guests gdiphit::the_default_host_matches_windows)
pub fn is_visible_point_i(state: State<'_>, (graphics, x, y, out): (GpGraphics, Coord, Coord, Va)) -> Result<Answer, Halt> {
    point(state, graphics, Point { x: Real::from_int(x.0), y: Real::from_int(y.0) }, out)
}

/// `GdipIsVisibleRect(描く先, x, y, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`is_visible_point`] の拒むもの、長さの単位の画素が 1 でない描く先の負の大きさと、塗れない四隅は `UnmeasuredClip`
/// - 後: 長方形の画素のどれかが見えれば 1、他は 0 を書く @test(sake::guests gdiphit::the_default_host_matches_windows)
pub fn is_visible_rect(state: State<'_>, (graphics, x, y, width, height, out): (GpGraphics, Real, Real, Real, Real, Va)) -> Result<Answer, Halt> {
    rectangle(state, graphics, [x, y, width, height], out)
}

/// `GdipIsVisibleRectI(描く先, x, y, 幅, 高さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`is_visible_rect`] の拒むもの
/// - 後: 整数を REAL に直した [`is_visible_rect`] の答え @test(sake::guests gdiphit::the_default_host_matches_windows)
pub fn is_visible_rect_i(state: State<'_>, (graphics, x, y, width, height, out): (GpGraphics, Coord, Coord, Extent, Extent, Va)) -> Result<Answer, Halt> {
    rectangle(state, graphics, [x.0, y.0, width.0, height.0].map(Real::from_int), out)
}

#[cfg(test)]
mod tests;
