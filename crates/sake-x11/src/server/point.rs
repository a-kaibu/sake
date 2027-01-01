//! 点の並びと、点を描く要求 (`PolyPoint`)。

use sake_geom::{Point, Rect};

use super::id::ContextId;
use super::{Code, Fail, Server};
use crate::wire::Fields;

/// 前の点からの座標 (`mode` 1) の足し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sum {
    /// 16 bit で足して回り込む (Xorg の `fbPolyPoint` と、折れ線の速い描き方の `fbFixCoordModePrevious`)。
    Wraps,
    /// 32 bit で足し続ける (折れ線の遅い描き方の `fbZeroLine`)。
    Widens,
}

/// 要求の残りの点の並び。`mode` が 1 なら、二つ目からは前の点からの座標。
pub(super) fn points(mode: u8, sum: Sum, fields: &mut Fields<'_>) -> Result<Vec<Point<i32>>, Fail> {
    let mut points = Vec::with_capacity(fields.remaining() / 4);
    let mut at = Point { x: 0_i32, y: 0_i32 };
    while fields.remaining() > 0 {
        let (x, y) = (fields.i16()?, fields.i16()?);
        let step = |from: i32, by: i16| {
            let reached = from.saturating_add(i32::from(by));
            match sum {
                Sum::Wraps => {
                    let [low, high, ..] = reached.to_le_bytes();
                    i32::from(i16::from_le_bytes([low, high]))
                }
                Sum::Widens => reached,
            }
        };
        at = if mode == 1 { Point { x: step(at.x, x), y: step(at.y, y) } } else { Point { x: i32::from(x), y: i32::from(y) } };
        points.push(at);
    }
    Ok(points)
}

/// 座標の読み方 (原点から 0、前の点から 1) を確かめて、drawable と GC の番号を読む。
pub(super) fn positioned(mode: u8, fields: &mut Fields<'_>) -> Result<(u32, ContextId), Fail> {
    if mode > 1 {
        return Err(Fail::Error(Code::Value, u32::from(mode)));
    }
    Ok((fields.u32()?, ContextId(fields.u32()?)))
}

/// drawable と GC の番号と、`size` バイトずつの図形の並びを読む。
pub(super) fn shapes<T>(fields: &mut Fields<'_>, size: usize, read: fn(&mut Fields<'_>) -> Result<T, Fail>) -> Result<(u32, ContextId, Vec<T>), Fail> {
    let drawable = fields.u32()?;
    let context = ContextId(fields.u32()?);
    if !fields.remaining().is_multiple_of(size) {
        return Err(Fail::Error(Code::Length, 0));
    }
    let mut items = Vec::new();
    while fields.remaining() > 0 {
        items.push(read(fields)?);
    }
    Ok((drawable, context, items))
}

impl Server {
    pub(super) fn poly_point(&mut self, mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_POINT: u8 = 64;
        let (drawable, id) = positioned(mode, fields)?;
        let points = points(mode, Sum::Wraps, fields)?;
        let (target, context) = self.drawing(drawable, id)?;
        // 同じ点を二度描けば二度演算するので、一点ずつ塗る。
        for at in points {
            let pixel = Rect { left: at.x, top: at.y, right: at.x.saturating_add(1), bottom: at.y.saturating_add(1) };
            self.paint(target, drawable, &context, &[pixel], POLY_POINT)?;
        }
        Ok(())
    }
}
