//! 線と図形の行き先: 記録の途中の DC のパスか、描ける面 (kikizake の GDI.PATH.RECORD)。
//!
//! ペンで引く関数は [`Canvas`] を受け取り、その作り手は [`sink`] だけなので、パスを記録している DC の面へ
//! 線を引くことはできない。

use sake_raster::gdi::arc::Turn;
use sake_raster::gdi::figure::{Segment, Spot};
use sake_raster::gdi::path::Recording;
use sake_raster::gdi::plane::Plane;

use super::{Target, draw_target};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::args::Hdc;
use crate::win::ctx::Ctx;
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::dcattr::undrawable;
use crate::win::gdi32::mapping::{Shift, bits};
use crate::win::gdi32::placement::Start;
use crate::win::gdi32::{DcState, Gdi, Hgdi};
use crate::win::state;

/// 線と図形を描ける面。パスを記録していない DC のもの。
pub(super) struct Canvas {
    /// 描く先の DC。
    dc: Hgdi,
    /// 描く先。
    target: Target,
}

impl Canvas {
    /// 描く先の DC。
    pub(super) const fn dc(&self) -> Hgdi {
        self.dc
    }

    /// 描く先。
    pub(super) const fn target(&self) -> &Target {
        &self.target
    }
}

/// 記録の途中のパスを持つ DC。
pub(super) struct Tape {
    /// 記録する DC。
    dc: Hgdi,
    /// 領域とパスを除いた DC の状態。
    state: DcState,
    /// 論理の点の写し方。
    plane: Plane,
}

impl Tape {
    /// パスの線を今の位置から続ける。
    ///
    /// # 契約
    /// - 前: `from` は [`Sink::position`]
    /// - 拒む: [`Tape::record`] の拒むもの
    /// - 後: 位置を動かした後か、パスの最後の点が `from` でなければ、`from` から新しい輪郭 @test(sake::guests gdipath::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 何も変えない
    pub(super) fn extend(&self, ctx: &mut Ctx<'_, '_, Gdi>, from: Spot, segments: impl IntoIterator<Item = Segment>) -> Result<(), End> {
        self.record(ctx, |path| path.extend(from, segments))
    }

    /// パスへ足す。
    ///
    /// # 契約
    /// - 前: 記録の途中のまま
    /// - 拒む: 記録が終わっていれば `End` (内部の不変条件の違反)
    /// - 後: DC のパスに `add` の足したもの @test(sake::guests gdipath::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 何も変えない
    pub(super) fn record(&self, ctx: &mut Ctx<'_, '_, Gdi>, add: impl FnOnce(&mut Recording)) -> Result<(), End> {
        add(ctx.dll_mut().dc_state_mut(self.dc).and_then(|dc| dc.path.recording()).ok_or(state("記録の途中のパスが無い"))?);
        Ok(())
    }
}

/// 線と図形の行き先。
pub(super) enum Sink {
    /// 記録の途中のパス。
    Path(Tape),
    /// 描ける面。
    Canvas(Canvas),
}

impl Sink {
    /// 領域とパスを除いた DC の状態。
    pub(super) const fn dc(&self) -> &DcState {
        match self {
            Sink::Path(tape) => &tape.state,
            Sink::Canvas(canvas) => &canvas.target.dc,
        }
    }

    /// 論理の点の写し方。
    ///
    /// # 契約
    /// - 拒む: 面へ描くときは、伸縮か世界の変換のある DC なら `Unsupported`
    /// - 後: 面へ描くなら [`DcState::shift`]、パスへの記録なら写像と DC のモードの写し方 ([`Plane::of`]) @test(sake::guests pathmap::the_default_host_matches_windows)
    pub(super) fn plane(&self, api: &'static str) -> Result<Plane, End> {
        match self {
            Sink::Path(tape) => Ok(tape.plane),
            Sink::Canvas(canvas) => canvas.target.dc.shift(api).map(Shift::plane),
        }
    }

    /// 装置の座標での今の位置。
    ///
    /// # 契約
    /// - 拒む: [`Sink::plane`] の拒むもの
    /// - 後: ArcTo の後なら弧の終わりの点 ([`Placement::start`](crate::win::gdi32::placement::Placement::start))、他は論理の点の画素の点 @test(sake::guests gdipath::the_default_host_matches_windows)
    pub(super) fn position(&self, api: &'static str) -> Result<Spot, End> {
        Ok(match self.dc().place.start() {
            Start::Device(at) => at,
            Start::Logical([x, y]) => self.plane(api)?.spot((x, y)),
        })
    }

    /// 図形の輪郭の向き (SetArcDirection)。
    pub(super) const fn turn(&self) -> Turn {
        if self.dc().attributes.arc_direction == 2 { Turn::Clockwise } else { Turn::Counterclockwise }
    }
}

/// DC `dc` の線と図形の行き先。
///
/// # 契約
/// - 拒む: DC でない、[`undrawable`] の設定の DC、記録の途中でなくて [`draw_target`] の拒むものなら `End`
/// - 後: BeginPath と EndPath の間ならパス、他は描く先 @test(sake::guests gdipath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, Hdc) -> Result<Sink, End>)]
pub(super) fn sink(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc) -> Result<Sink, End> {
    let current = dc_ref_of(ctx.dll(), api, dc.0)?;
    if !current.path.records() {
        return Ok(Sink::Canvas(Canvas { dc: Hgdi(dc.0), target: draw_target(ctx, api, dc.0)? }));
    }
    match undrawable(current) {
        Some(case) => Err(unsupported(api, case)),
        None => Ok(Sink::Path(Tape { dc: Hgdi(dc.0), state: current.bare(), plane: Plane::of(current.place.map(), bits(ctx)) })),
    }
}
