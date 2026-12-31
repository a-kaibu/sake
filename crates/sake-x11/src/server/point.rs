//! 点の並びと、点を描く要求 (`PolyPoint`)。

use sake_geom::{Point, Rect};

use super::id::ContextId;
use super::{Code, Fail, Server};
use crate::wire::Fields;

/// 要求の残りの点の並び。`mode` が 1 なら、二つ目からは前の点からの座標で、16 bit で足して回り込む (Xorg の `fbPolyPoint`)。
pub(super) fn points(mode: u8, fields: &mut Fields<'_>) -> Result<Vec<Point<i32>>, Fail> {
    let mut points = Vec::with_capacity(fields.remaining() / 4);
    let (mut across, mut down) = (0_i16, 0_i16);
    while fields.remaining() > 0 {
        let (x, y) = (fields.i16()?, fields.i16()?);
        (across, down) = if mode == 1 { (across.wrapping_add(x), down.wrapping_add(y)) } else { (x, y) };
        points.push(Point { x: i32::from(across), y: i32::from(down) });
    }
    Ok(points)
}

impl Server {
    pub(super) fn poly_point(&mut self, mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_POINT: u8 = 64;
        // 座標の読み方は、原点から (0) と前の点から (1)。
        if mode > 1 {
            return Err(Fail::Error(Code::Value, u32::from(mode)));
        }
        let drawable = fields.u32()?;
        let id = ContextId(fields.u32()?);
        let points = points(mode, fields)?;
        let (target, context) = self.drawing(drawable, id)?;
        // 同じ点を二度描けば二度演算するので、一点ずつ塗る。
        for at in points {
            let pixel = Rect { left: at.x, top: at.y, right: at.x.saturating_add(1), bottom: at.y.saturating_add(1) };
            self.paint(target, drawable, &context, &[pixel], POLY_POINT)?;
        }
        Ok(())
    }
}
