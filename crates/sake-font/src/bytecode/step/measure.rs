//! 点の間の測り方。

use super::*;

impl Machine<'_> {
    /// 差 (`dx`, `dy`) の向き `onto` への射影。
    pub(super) fn project(&self, onto: Vector, dx: i64, dy: i64) -> Option<i64> {
        match self.raster {
            Raster::Bilevel => onto.project(dx, dy),
            Raster::Grayscale | Raster::ClearType(_) | Raster::Natural => onto.project_by_parts(dx, dy),
        }
    }

    /// 差 (`dx`, `dy`) の向きの単位の向き。
    pub(super) fn unit(&self, dx: i64, dy: i64) -> Option<Vector> {
        match self.raster {
            Raster::Bilevel => Vector::normalized(dx, dy),
            Raster::Grayscale | Raster::ClearType(_) | Raster::Natural => Vector::nearest_unit(dx, dy),
        }
    }

    /// 射影の向きの距離 `distance` だけ動くための、自由の向きの動き。
    pub(super) fn displacement(&self, distance: i64) -> Option<Pair<i64>> {
        let dot = self.fdot()?;
        let (free, across) = (self.state.freedom, self.state.freedom.x);
        // ClearType の字と灰色の描画で、自由の向きが射影の向きと違う斜めの動きは、横の大きさを 1 小さくするのが逆向きのときになる。
        if (self.glyph.is_some() || self.raster == Raster::Grayscale) && distance != 0 && across != dot && free != self.state.projection {
            let wide = if across == 0 {
                0
            } else {
                let moved = muldiv(distance, across, dot)?;
                if (distance < 0) == (across < 0) { moved } else { moved.checked_sub(moved.signum())? }
            };
            let tall = if free.y == 0 { 0 } else { muldiv(distance, free.y, dot)? };
            return Some(Pair { wide, tall });
        }
        let along = |part: i64| if part == 0 { Some(0) } else { muldiv(distance, part, dot) };
        Some(Pair { wide: along(self.state.freedom.x)?, tall: along(self.state.freedom.y)? })
    }

    /// 区域 zp`side` の点 `point` の今の座標を `by` だけ動かし、自由の向きの軸に触った印を付ける。
    pub(super) fn shift(&mut self, side: usize, point: usize, by: Pair<i64>) -> Option<()> {
        let free = self.state.freedom;
        let knot = self.knot_mut(side, point)?;
        knot.now.wide = knot.now.wide.checked_add(by.wide)?;
        knot.now.tall = knot.now.tall.checked_add(by.tall)?;
        knot.touched.wide |= free.x != 0;
        knot.touched.tall |= free.y != 0;
        Some(())
    }

    /// 区域 zp`side` の点 `point` を、射影の向きの座標が `distance` 増えるように動かす。
    #[flux_rs::spec(fn(&mut Self, usize, usize, i64) -> Option<()>)]
    pub(super) fn travel(&mut self, side: usize, point: usize, distance: i64) -> Option<()> {
        let by = self.displacement(distance)?;
        self.shift(side, point, by)
    }

    /// 区域 zp`side` の点 `point` の元の座標を、射影の向きの座標が `distance` 増えるように動かす (影の区域の点を置く)。
    #[flux_rs::spec(fn(&mut Self, usize, usize, i64) -> Option<()>)]
    pub(super) fn travel_original(&mut self, side: usize, point: usize, distance: i64) -> Option<()> {
        let by = self.displacement(distance)?;
        let knot = self.knot_mut(side, point)?;
        knot.first.wide = knot.first.wide.checked_add(by.wide)?;
        knot.first.tall = knot.first.tall.checked_add(by.tall)?;
        Some(())
    }

    /// `to` - `from` の射影。
    pub(super) fn apart(&self, onto: Vector, to: Pair<i64>, from: Pair<i64>) -> Option<i64> {
        self.project(onto, to.wide.checked_sub(from.wide)?, to.tall.checked_sub(from.tall)?)
    }

    /// 二点の今の座標の、射影の向きの距離。
    pub(super) fn now_apart(&self, to: Knot, from: Knot) -> Option<i64> {
        self.apart(self.state.projection, to.now, from.now)
    }

    /// 二点の元の輪郭の、dual の向きの距離。字の区域の点は em の単位の差に大きさを掛けて測る。
    pub(super) fn original_apart(&self, to: Knot, from: Knot, twilight: bool) -> Option<i64> {
        let dual = self.state.dual;
        if twilight || self.composite {
            return self.apart(dual, to.first, from.first);
        }
        let (dx, dy) = (to.units.wide.checked_sub(from.units.wide)?, to.units.tall.checked_sub(from.units.tall)?);
        if self.ppem.wide == self.ppem.tall {
            return scaled(self.project(dual, dx, dy)?, self.ppem.wide.checked_mul(PIXEL)?, self.upm);
        }
        let by = |units: i64, ppem: i64| scaled(units, ppem.checked_mul(PIXEL)?, self.upm);
        self.project(dual, by(dx, self.ppem.wide)?, by(dy, self.ppem.tall)?)
    }

    /// zp`one` か zp`two` が影の区域か。
    pub(super) fn shadowed(&self, one: usize, two: usize) -> Option<bool> {
        Some(*self.state.zones.get(one)? == Zone::Twilight || *self.state.zones.get(two)? == Zone::Twilight)
    }

    /// 射影の向きの大きさの、大きい方の大きさに対する比 (16.16)。
    pub(super) fn stretch(&self) -> Option<i64> {
        let onto = self.state.projection;
        if onto.y == 0 {
            return Some(self.ratio.wide);
        }
        if onto.x == 0 || self.ratio.wide == self.ratio.tall {
            return Some(self.ratio.tall);
        }
        let part = |ratio: i64, component: i64| muldiv(ratio, component, UNIT);
        let (wide, tall) = (part(self.ratio.wide, onto.x)?, part(self.ratio.tall, onto.y)?);
        let squares = wide.checked_mul(wide)?.checked_add(tall.checked_mul(tall)?)?;
        i64::try_from(squares.unsigned_abs().isqrt()).ok()
    }
}
