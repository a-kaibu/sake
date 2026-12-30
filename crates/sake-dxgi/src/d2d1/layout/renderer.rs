//! 文字の並びを描くあいだに DirectWrite が呼び返す、描く側のインターフェイス。

use sake_d2d1_core::places::per_dip;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use crate::d2d1::D2d1;
use crate::d2d1::text::glyph_run;
use super::{painter, unmeasured};

/// 一インチの点の数 `dots` の、1 DIP の画素の数 (横)。
pub(super) fn dips(dots: [Real; 2]) -> Real {
    let [across, _] = per_dip(dots);
    across
}

/// IDWriteTextRenderer::DrawGlyphRun。
///
/// # 契約
/// - 拒む: 描き手でないポインタ、描く効果があるか、DrawGlyphRun の拒む並びなら `End`
/// - 後: 描き手のブラシで ID2D1RenderTarget::DrawGlyphRun と同じに描く @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn renderer_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, _context, x, y, measuring, run, _description, effect): (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextRenderer::DrawGlyphRun";
    let painter = painter(ctx, API, this.0)?;
    if effect.0 != 0 {
        return Err(unmeasured(API));
    }
    glyph_run(ctx, painter.target, [x, y], run, painter.brush, measuring.0)
}
