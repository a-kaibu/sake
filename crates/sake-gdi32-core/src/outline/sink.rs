//! 線と図形の行き先: 記録の途中の DC のパスか、描ける面 (kikizake の GDI.PATH.RECORD)。

use sake_raster::gdi::arc::Turn;
use sake_raster::gdi::figure::{Segment, Spot};
use sake_raster::gdi::map::{Bits, Graphics};
use sake_raster::gdi::path::Recording;
use sake_raster::gdi::plane::Plane;
use sake_raster::gdi::wide::Diameter;
use sake_raster::geom::Point;
use sake_winapi::args::Hdc;
use sake_winapi::step::Halt;

use super::{broken, refused};
use crate::canvas::{Target, undrawable};
use crate::clipping::{Table, current, shift};
use crate::dc::Hgdi;
use crate::drawing::draw_target;
use crate::placement::Start;
use crate::state::DcState;
use crate::stroke::{PenDraw, Shaped, inside_diameter};

/// 図形の箱の右と下の縁の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edges {
    /// 入らない (GM_COMPATIBLE)。
    Excluded,
    /// 入る (平行移動だけの写像の GM_ADVANCED)。
    Included,
}

/// 線と図形を描ける面。パスを記録していない DC のもの。
pub(super) struct Paper {
    /// 描く先の DC。
    dc: Hgdi,
    /// 描く先。
    target: Target,
}

impl Paper {
    /// 描く先の DC。
    pub(super) const fn dc(&self) -> Hgdi {
        self.dc
    }

    /// 描く先。
    pub(super) const fn target(&self) -> &Target {
        &self.target
    }

    /// 図形が右と下の縁まで入る面か: 平行移動だけの写像の GM_ADVANCED の DC (CI の Windows の guest/gmadv.golden)。
    pub(super) fn edges(&self) -> Edges {
        let map = self.target.dc.place().map();
        if map.graphics() == Graphics::Advanced && map.shift().is_some() { Edges::Included } else { Edges::Excluded }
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
    /// パスの線を今の位置 `from` ([`Sink::position`]) から続ける。位置を動かした後か、パスの最後の点が `from` でなければ、
    /// `from` から新しい輪郭。
    pub(super) fn extend(&self, table: &mut dyn Table, from: Spot, segments: impl IntoIterator<Item = Segment>) -> Result<(), Halt> {
        self.record(table, |path| path.extend(from, segments))
    }

    /// 記録する図形の箱を内へ寄せるペンの直径 ([`inside_diameter`])。パスの記録でも、太い PS_INSIDEFRAME のペンを選んでいれば
    /// 図形の箱は内へ寄る (guest/insidepath.golden)。
    pub(super) fn inside_pen(&self, table: &mut dyn Table) -> Result<Option<Diameter>, Halt> {
        table.state_mut(self.dc).ok_or(broken("DC が無い"))?.pen.apply();
        let pen = table.pen_on(&self.state).map(|pen| PenDraw::shaped(self.state.place().map(), Shaped { style: pen.style, width: pen.width, ext: pen.ext }, pen.user));
        inside_diameter(pen.as_ref())
    }

    /// DC の記録の途中のパスへ足す。
    pub(super) fn record(&self, table: &mut dyn Table, add: impl FnOnce(&mut Recording)) -> Result<(), Halt> {
        add(table.dc_mut(self.dc).and_then(|dc| dc.path.recording()).ok_or(broken("記録の途中のパスが無い"))?);
        Ok(())
    }
}

/// 線と図形の行き先。
pub(super) enum Sink {
    /// 記録の途中のパス。
    Path(Tape),
    /// 描ける面。
    Paper(Paper),
}

impl Sink {
    /// 領域とパスを除いた DC の状態。
    pub(super) const fn dc(&self) -> &DcState {
        match self {
            Sink::Path(tape) => &tape.state,
            Sink::Paper(paper) => &paper.target.dc,
        }
    }

    /// 論理の点の写し方。面へ描くなら平行移動か整数倍の拡大 (縁まで入る面はパスと同じ写し方)、パスへの記録なら写像と DC
    /// のモードの写し方 ([`Plane::of`])。
    pub(super) fn plane(&self) -> Result<Plane, Halt> {
        match self {
            Sink::Path(tape) => Ok(tape.plane),
            Sink::Paper(paper) if paper.edges() == Edges::Included || paper.target.dc.place().map().magnification().is_some() => Ok(Plane::of(paper.target.dc.place().map(), Bits::Narrow)),
            Sink::Paper(paper) => shift(&paper.target.dc).map(Plane::Shift),
        }
    }

    /// 箱に入る図形と `Polygon` の点の写し方。[`Sink::plane`] に加えて、GM_COMPATIBLE の整数倍でない伸縮の写像の面にも描く。
    /// 描画は写像を読んだ後も点を丸めて写す (CI の Windows の guest/scaleshape.golden)。
    pub(super) fn corner_plane(&self) -> Result<Plane, Halt> {
        match self {
            Sink::Paper(paper) if paper.target.dc.place().map().shift().is_none() && paper.target.dc.place().map().maps_corners() => {
                let mut settled = *paper.target.dc.place().map();
                settled.settle();
                Ok(Plane::of(&settled, Bits::Wide))
            }
            Sink::Path(_) | Sink::Paper(_) => self.plane(),
        }
    }

    /// 太い PS_INSIDEFRAME の図形の点の写し方。GM_ADVANCED でも縁は入らない (guest/gmadv.golden の inside)。
    pub(super) fn inside_plane(&self) -> Result<Plane, Halt> {
        match self {
            Sink::Paper(paper) if paper.edges() == Edges::Included => shift(&paper.target.dc).map(Plane::Shift),
            Sink::Path(_) | Sink::Paper(_) => self.corner_plane(),
        }
    }

    /// 装置の座標での今の位置。`ArcTo` の後なら弧の終わりの点、他は論理の点の画素の点。
    pub(super) fn position(&self) -> Result<Spot, Halt> {
        self.position_by(|| self.plane())
    }

    /// [`Sink::position`] の、論理の点を写し方 `plane` で写すもの。
    pub(super) fn position_by(&self, plane: impl FnOnce() -> Result<Plane, Halt>) -> Result<Spot, Halt> {
        Ok(match self.dc().place().start() {
            Start::Device(at) | Start::Closed { at, .. } => at,
            Start::Logical([x, y]) => plane()?.spot(Point { x, y }),
        })
    }

    /// 図形の輪郭の向き (`SetArcDirection`)。
    pub(super) const fn turn(&self) -> Turn {
        if self.dc().attributes.arc_direction() == 2 { Turn::Clockwise } else { Turn::Counterclockwise }
    }
}

/// DC `dc` の線と図形の行き先: `BeginPath` と `EndPath` の間ならパス、他は描く先。
pub(super) fn sink(table: &dyn Table, bits: Bits, dc: Hdc) -> Result<Sink, Halt> {
    let held = current(table, dc)?;
    if !held.path.records() {
        return Ok(Sink::Paper(Paper { dc: Hgdi(dc.0), target: draw_target(table, dc)? }));
    }
    match undrawable(held, table.standard_space()) {
        Some(case) => Err(refused(case)),
        None => Ok(Sink::Path(Tape { dc: Hgdi(dc.0), state: held.bare(), plane: Plane::of(held.place().map(), bits) })),
    }
}
