//! 弧を描く要求 (`PolyArc`・`PolyFillArc`)。画素は Xorg の `mi` の決まり。

use sake_geom::Rect;

use self::zero::pixels;
use super::id::ContextId;
use super::{Code, Fail, Server, Unsupported};
use crate::wire::Fields;

mod angle;
mod fill;
mod zero;

/// 弧の欄。角度は 1/64 度で、`sweep` は反時計回り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Arc {
    x: i16,
    y: i16,
    width: u16,
    height: u16,
    start: i16,
    sweep: i16,
}

/// 円でない弧で、整数の計算が Xorg の桁に収まる一番大きい大きさ (`miCanZeroArc`)。
const LARGEST: u16 = 800;
const POLY_ARC: u8 = 68;
const FILL_ARC: u8 = 71;

/// drawable と GC の番号と、12 バイトずつの弧の並び。
fn arcs(fields: &mut Fields<'_>) -> Result<(u32, ContextId, Vec<Arc>), Fail> {
    let drawable = fields.u32()?;
    let context = ContextId(fields.u32()?);
    if !fields.remaining().is_multiple_of(12) {
        return Err(Fail::Error(Code::Length, 0));
    }
    let mut arcs = Vec::with_capacity(fields.remaining() / 12);
    while fields.remaining() > 0 {
        arcs.push(Arc { x: fields.i16()?, y: fields.i16()?, width: fields.u16()?, height: fields.u16()?, start: fields.i16()?, sweep: fields.i16()? });
    }
    Ok((drawable, context, arcs))
}

/// 高さ 1 の横の区間。
fn run(left: i64, y: i64, width: i64) -> Rect<i32> {
    let narrow = |value: i64| sake_num::Clamped::clamped(value);
    Rect { left: narrow(left), top: narrow(y), right: narrow(left.saturating_add(width)), bottom: narrow(y.saturating_add(1)) }
}

impl Server {
    pub(super) fn poly_arc(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let (drawable, id, arcs) = arcs(fields)?;
        let (target, context) = self.thin(drawable, id, POLY_ARC)?;
        if arcs.iter().any(|arc| arc.width != arc.height && (arc.width > LARGEST || arc.height > LARGEST)) {
            return Err(Fail::Unsupported(Unsupported::Argument(POLY_ARC)));
        }
        // 同じ画素を二度描けば二度演算するので、一点ずつ塗る。
        for (x, y) in arcs.iter().flat_map(pixels) {
            self.paint(target, drawable, &context, &[run(x, y, 1)], POLY_ARC)?;
        }
        Ok(())
    }

    pub(super) fn poly_fill_arc(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let (drawable, id, arcs) = arcs(fields)?;
        let (target, context) = self.drawing(drawable, id)?;
        for arc in &arcs {
            let areas: Vec<Rect<i32>> = fill::spans(arc, context.pie).into_iter().map(|(left, y, width)| run(left, y, width)).collect();
            self.paint(target, drawable, &context, &areas, FILL_ARC)?;
        }
        Ok(())
    }
}
