//! 塗り・線・絵の呼び出し。描く先の絵が画素を写しと分け合っていれば、分けてから描き直す。

use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::clip::{Block, bounds_of};
use sake_gdiplus_rules::graphics::{Graphics, Settings};
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::{everywhere, reach};
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::turned;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Coord, DataLength, Extent, GpBrush, GpGraphics, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use crate::cases::GdiplusCase;
use crate::image::sole::{self, Job, Waiting};
use crate::objects::{answer, held, rows};
use crate::paint::picture::calls::Picture;
use crate::paint::ellipse::Ellipse;
use crate::paint::filled;
use crate::paint::curves::Curve;
use crate::paint::outlines::Lines;
use crate::paint::shaped::{Prepared, prepared};
use crate::paint::polygon::Polygon;
use crate::paint::{Canvas, Drawn, State, canvas_of, cover_with, surface_of};

/// 描くもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Order {
    /// 長方形を筆で塗る。
    Fill {
        /// 描く先。
        graphics: u32,
        /// 筆。
        brush: u32,
        /// x, y, 幅, 高さ。
        rect: [Real; 4],
    },
    /// 多角形を筆で塗る。
    Polygon(Polygon),
    /// 楕円を筆で塗る。
    Ellipse(Ellipse),
    /// 道を筆で塗る。
    Path {
        /// 描く先。
        graphics: u32,
        /// 筆。
        brush: u32,
        /// 道。
        path: filled::Source,
    },
    /// 全てを一色にする。
    Clear {
        /// 描く先。
        graphics: u32,
        /// 色。
        color: u32,
    },
    /// ペンで線を引く。
    Lines(Lines),
    /// ペンで曲線や道の枠線を引く。
    Curve(Curve),
    /// 長方形の並びを順に塗る。
    Rects {
        /// 描く先。
        graphics: u32,
        /// 筆。
        brush: u32,
        /// x, y, 幅, 高さの並び。
        rects: Vec<[Real; 4]>,
    },
    /// 絵を置く。
    Picture(Picture),
}

/// 画素の確保を待つ描くもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Again {
    waiting: Waiting,
    order: Order,
}

impl Order {
    fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        match self {
            Order::Fill { graphics, brush, rect } => fill(state, (*graphics, *brush), *rect),
            Order::Polygon(polygon) => polygon.run(state),
            Order::Ellipse(ellipse) => ellipse.run(state),
            Order::Path { graphics, brush, path } => filled::run(state, (*graphics, *brush), path),
            Order::Clear { graphics, color } => clear(state, *graphics, *color),
            Order::Lines(lines) => lines.run(state),
            Order::Curve(curve) => curve.run(state),
            Order::Rects { graphics, brush, rects } => fill_each(state, (*graphics, *brush), rects),
            Order::Picture(picture) => picture.run(state),
        }
    }
}

/// 描く。分けるものがあれば、画素の確保を頼む。
pub(super) fn settle(mut state: State<'_>, order: Order) -> Result<Step<Allocate, Again>, Halt> {
    Ok(match order.run(&mut state)? {
        Drawn::Done(status) => Step::Done(answer(status)),
        Drawn::Split(image) => match sole::begin(state.image, image, Job::Split)? {
            Step::Ask(ask, waiting) => Step::Ask(ask, Again { waiting, order }),
            Step::Done(answered) => Step::Done(answered),
        },
    })
}

/// 確保した画素へ分けてから描き直す。
pub(super) fn again(mut state: State<'_>, Again { waiting, order }: Again, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Again>, Halt> {
    match sole::finish(state.image.reborrow(), waiting, reply)? {
        Step::Done(answered) if answered == answer(Status::Ok) => settle(state, order),
        Step::Done(answered) => Ok(Step::Done(answered)),
        Step::Ask(ask, waiting) => Ok(Step::Ask(ask, Again { waiting, order })),
    }
}

/// 描く呼び出しの処理を作る。
macro_rules! drawing {
    ($(#[$doc:meta])* $name:ident($args:ty) = $parse:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl sake_winapi::step::Operation for $name {
            type Args = $args;
            type State<'a> = crate::paint::State<'a>;
            type Ask = sake_winapi::alloc::Allocate;
            type Next = crate::paint::calls::Again;

            fn start(mut state: Self::State<'_>, args: Self::Args) -> Result<sake_winapi::step::Step<Self::Ask, Self::Next>, sake_winapi::step::Halt> {
                let parse: fn(&mut crate::paint::State<'_>, Self::Args) -> Result<Result<crate::paint::calls::Order, sake_gdiplus_rules::status::Status>, sake_winapi::step::Halt> = $parse;
                match parse(&mut state, args)? {
                    Ok(order) => crate::paint::calls::settle(state, order),
                    Err(status) => Ok(sake_winapi::step::Step::Done(crate::objects::answer(status))),
                }
            }

            fn resume(state: Self::State<'_>, next: Self::Next, reply: Option<Vec<u32>>) -> Result<sake_winapi::step::Step<Self::Ask, Self::Next>, sake_winapi::step::Halt> {
                crate::paint::calls::again(state, next, reply)
            }
        }
    };
}
pub(super) use drawing;

/// 筆 `brush` で、描く先 `graphics` の長方形 (x, y, 幅, 高さ) を塗る。
fn fill(state: &mut State<'_>, ids: (u32, u32), rect: [Real; 4]) -> Result<Drawn, Halt> {
    let Prepared { graphics: held_graphics, brush, canvas } = match prepared(state, ids)? {
        Ok(found) => found,
        Err(status) => return Ok(Drawn::Done(status)),
    };
    let transformed = || Halt::Refused(GdiplusCase::TransformedDrawing.into());
    let dots = held_graphics.page.dots();
    let world = held_graphics.placing();
    let place = if let Some(placed) = Matrix::placed(rect, &world) {
        reach(PerUnit(dots).scaled(placed), held_graphics.smoothing, canvas.size)
    } else {
        let [_, _, width, height] = rect;
        let corners = PerUnit(dots).corners(&world, rect);
        turned(corners, (width, height), held_graphics.smoothing).ok_or_else(transformed)?
    };
    let gdi_fill = matches!(brush, Brush::Solid { color } if color >> 24 == 0xff) && !matches!(held_graphics.smoothing, 4 | 5) && world.is_identity() && Compose::of(held_graphics.mode) == Compose::Over;
    cover_with(state, &Canvas { gdi_fill, ..canvas }, &brush, place)
}

fn fill_each(state: &mut State<'_>, ids: (u32, u32), rects: &[[Real; 4]]) -> Result<Drawn, Halt> {
    for &rect in rects {
        match fill(state, ids, rect)? {
            Drawn::Done(Status::Ok) => {}
            other @ (Drawn::Done(_) | Drawn::Split(_)) => return Ok(other),
        }
    }
    Ok(Drawn::Done(Status::Ok))
}

/// 合成の仕方と変換と滑らかさによらず、切り抜きの中の全ての画素を色で置き換える。
fn clear(state: &mut State<'_>, graphics: u32, color: u32) -> Result<Drawn, Halt> {
    let held_graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Drawn::Done(status)),
    };
    let canvas = match canvas_of(state, &held_graphics)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Drawn::Done(status)),
    };
    let mut settings = canvas.held;
    settings.mode = 1;
    let place = everywhere(canvas.size);
    cover_with(state, &Canvas { held: settings, ..canvas }, &Brush::Solid { color }, place)
}

drawing! {
    /// `GdipFillRectangle(描く先, 筆, 左, 上, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: 描く先か筆が NULL なら InvalidParameter。長方形は長さの単位と倍率で画素に直して塗る @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_fill_colors_the_pixels_of_an_image)
    FillRectangle((GpGraphics, GpBrush, Real, Real, Real, Real)) = |_, (graphics, brush, x, y, width, height)| Ok(Ok(Order::Fill { graphics: graphics.0, brush: brush.0, rect: [x, y, width, height] }))
}

drawing! {
    /// `GdipFillRectangleI(描く先, 筆, 左, 上, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: 四つの値を単精度の数に直した [`FillRectangle`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_fill_colors_the_pixels_of_an_image)
    FillRectangleI((GpGraphics, GpBrush, Coord, Coord, Extent, Extent)) = |_, (graphics, brush, x, y, width, height)| Ok(Ok(Order::Fill { graphics: graphics.0, brush: brush.0, rect: [x.0, y.0, width.0, height.0].map(Real::from_int) }))
}

/// 長方形の並びを読んで、順に塗る注文にする。
///
/// # 契約
/// - 後: 描く先か筆か並びが NULL か、数が 1 より少なければ InvalidParameter @test(sake::guests gdipoutc::the_default_host_matches_windows)
fn parse_fills(state: &mut State<'_>, (graphics, brush): (u32, u32), (at, count): (Va, i32), real: fn(u32) -> Real) -> Result<Result<Order, Status>, Halt> {
    let Ok(count) = usize::try_from(count) else { return Ok(Err(Status::InvalidParameter)) };
    if graphics == 0 || brush == 0 || at.get() == 0 || count == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    let rects = rows(&mut state.image.guest, at, count)?.into_iter().map(|rect: [u32; 4]| rect.map(real)).collect();
    Ok(Ok(Order::Rects { graphics, brush, rects }))
}

drawing! {
    /// `GdipFillRectangles(描く先, 筆, 長方形, 数)`。
    ///
    /// # 契約
    /// - 後: [`parse_fills`] の答え @test(sake::guests gdipoutc::the_default_host_matches_windows)
    FillRectangles((GpGraphics, GpBrush, Va, DataLength)) = |state, (graphics, brush, at, count)| parse_fills(state, (graphics.0, brush.0), (at, count.0.cast_signed()), Real::from_bits)
}

drawing! {
    /// `GdipFillRectanglesI`。[`FillRectangles`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`parse_fills`] の答え @test(sake::guests gdipoutc::the_default_host_matches_windows)
    FillRectanglesI((GpGraphics, GpBrush, Va, DataLength)) = |state, (graphics, brush, at, count)| parse_fills(state, (graphics.0, brush.0), (at, count.0.cast_signed()), |word| Real::from_int(word.cast_signed()))
}

drawing! {
    /// `GdipGraphicsClear(描く先, 色)`。
    ///
    /// # 契約
    /// - 後: 描く先が NULL なら InvalidParameter。他は切り抜きの中の全ての画素を色で置き換える @test(sake::guests gdipmode::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_fill_colors_the_pixels_of_an_image)
    GraphicsClear((GpGraphics, Number)) = |_, (graphics, color)| Ok(Ok(Order::Clear { graphics: graphics.0, color: color.0 }))
}

/// 見える範囲 (切り抜きのうち絵の中の描いてよい画素) を含む長方形と、描く先の設定。
fn seen(state: &State<'_>, graphics: u32) -> Result<Result<(Option<Block>, Settings), Status>, Halt> {
    let held_graphics: &Graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let settings = held_graphics.settings();
    Ok(surface_of(state, held_graphics)?.map(|surface| (settings.seen().met(&surface).bounds(), settings)))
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
    let (block, settings) = match seen(&state, graphics.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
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
    let empty = match seen(&state, graphics.0)? {
        Ok((block, _)) => u32::from(block.is_none()),
        Err(status) => return Ok(answer(status)),
    };
    state.image.guest.write(out, &empty.to_le_bytes())?;
    Ok(answer(Status::Ok))
}
