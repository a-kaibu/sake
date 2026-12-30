//! 描く側のインターフェイス (IDWriteTextRenderer) の DrawUnderline と DrawStrikethrough。

use sake_vector::cover::hinted;
use sake_vector::matrix::IDENTITY;
use sake_vector::paint::Canvas;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Painter, paint};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::places::Placed;

/// 描き手の描く先とブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renderer {
    /// 描画先。
    pub target: u32,
    /// ブラシ。
    pub brush: u32,
}

/// 線の記述の、置き方を決める欄。
#[derive(Clone, Copy)]
struct Rule {
    origin: [Real; 2],
    width: u32,
    thickness: u32,
    offset: u32,
    direction: u32,
    measuring: u32,
}

/// 描き手 `this` の描く先とブラシ。`line` が NULL か、描く効果を渡せば止まる。
fn asked(painter: &Painter<'_>, this: u32, line: Va, effect: u32) -> Result<Renderer, Halt> {
    let renderer = painter.painting.renderer(this).map_err(refused)?;
    given(&[line])?;
    if effect != 0 {
        return Err(refused(D2d1Case::UnmeasuredText));
    }
    Ok(renderer)
}

/// 線を長方形として塗る。
fn ruled(painter: Painter<'_>, renderer: Renderer, rule: Rule) -> Result<Answer, Halt> {
    if rule.direction != 0 {
        return Err(refused(D2d1Case::UnmeasuredText));
    }
    let [width, thickness, offset] = [rule.width, rule.thickness, rule.offset].map(Real::from_bits);
    let rect = Placed { origin: rule.origin, size: [width, thickness] }.lowered(offset).edges();
    paint(painter.painting, renderer.target, |painting, canvas| {
        // GDI の測り方の線は、画素の境に置いて縁をぼかさない。
        let smooth = canvas.smooth && rule.measuring == 0;
        let snapped = if rule.measuring == 0 { None } else { hinted(canvas.matrix, rect) };
        let (canvas, rect) = match snapped {
            Some(snapped) => (Canvas { matrix: IDENTITY, smooth, ..*canvas }, snapped),
            None => (Canvas { smooth, ..*canvas }, rect),
        };
        let placed = canvas.place(rect)?;
        painting.inked(renderer.brush, &canvas, placed.into_iter().collect())
    })
}

/// IDWriteTextRenderer::DrawUnderline。
///
/// # 契約
/// - 拒む: 描き手でない、NULL の記述、描く効果、右から左の線、測っていないブラシ
/// - 後: 下線の長方形をブラシで塗って S_OK @test(sake_d2d1_core::paints::tests::rules_are_filled) @test(sake::guests d2dlayout::the_default_host_matches_windows)
pub fn draw_underline(mut painter: Painter<'_>, (this, _context, x, y, line, effect): (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Answer, Halt> {
    let renderer = asked(&painter, this.0, line, effect.0)?;
    let [width, thickness, offset, _height, direction, _flow, _locale, measuring] = words::<8>(&mut painter.guest, line)?;
    ruled(painter, renderer, Rule { origin: [x, y], width, thickness, offset, direction, measuring })
}

/// IDWriteTextRenderer::DrawStrikethrough。
///
/// # 契約
/// - 拒む: [`draw_underline`] と同じ
/// - 後: 取り消し線の長方形をブラシで塗って S_OK @test(sake_d2d1_core::paints::tests::rules_are_filled) @test(sake::guests d2dlayout::the_default_host_matches_windows)
pub fn draw_strikethrough(mut painter: Painter<'_>, (this, _context, x, y, line, effect): (ComObject, Va, Real, Real, Va, ComObject)) -> Result<Answer, Halt> {
    let renderer = asked(&painter, this.0, line, effect.0)?;
    let [width, thickness, offset, direction, _flow, _locale, measuring] = words::<7>(&mut painter.guest, line)?;
    ruled(painter, renderer, Rule { origin: [x, y], width, thickness, offset, direction, measuring })
}

