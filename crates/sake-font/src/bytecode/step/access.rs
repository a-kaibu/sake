//! 積んだ値・点・制御値の読み書き。

use super::*;

impl Machine<'_> {
    /// 積んだ値を一つ下ろす。
    #[flux_rs::spec(fn(&mut Self) -> Option<i64>)]
    pub(in crate::bytecode) fn pop(&mut self) -> Option<i64> {
        self.stack.pop()
    }

    /// 積んだ番号を一つ下ろす。
    #[flux_rs::spec(fn(&mut Self) -> Option<usize>)]
    pub(super) fn index(&mut self) -> Option<usize> {
        usize::try_from(self.pop()?).ok()
    }

    /// 区域の番号を一つ下ろす。
    pub(super) fn zone(&mut self) -> Option<Zone> {
        match self.pop()? {
            0 => Some(Zone::Twilight),
            1 => Some(Zone::Glyph),
            _ => None,
        }
    }

    /// 区域 `zone` の点の並び。
    fn points(&self, zone: Zone) -> &[Knot] {
        match zone {
            Zone::Twilight => &self.twilight,
            Zone::Glyph => &self.knots,
        }
    }

    /// 区域 `zone` の点の並びの場所。
    pub(super) fn points_mut(&mut self, zone: Zone) -> &mut [Knot] {
        match zone {
            Zone::Twilight => &mut self.twilight,
            Zone::Glyph => &mut self.knots,
        }
    }

    /// 区域 zp`side` の点 `point`。
    pub(in crate::bytecode) fn knot(&self, side: usize, point: usize) -> Option<Knot> {
        self.points(*self.state.zones.get(side)?).get(point).copied()
    }

    /// 区域 zp`side` の点 `point` の場所。
    pub(super) fn knot_mut(&mut self, side: usize, point: usize) -> Option<&mut Knot> {
        let zone = *self.state.zones.get(side)?;
        self.points_mut(zone).get_mut(point)
    }

    /// 基準の点 rp`which`。
    pub(super) fn reference(&self, which: usize) -> Option<usize> {
        self.state.references.get(which).copied()
    }

    /// 射影の向きの em の画素の数。
    pub(super) fn pixels_per_em(&self) -> Option<i64> {
        let largest = self.ppem.wide.max(self.ppem.tall);
        muldiv(largest, self.stretch()?, ONE)
    }

    /// CVT の番号 `index` の値を、射影の向きの大きさで。
    pub(super) fn control_value(&self, index: usize) -> Option<i64> {
        Some(nearest(self.controls.get(index)?.checked_mul(self.stretch()?)?, Over(ONE)))
    }

    /// CVT の番号 `index` に、射影の向きの大きさの値 `value` を書く。
    #[flux_rs::spec(fn(&mut Self, usize, i64) -> Option<()>)]
    pub(super) fn write_control(&mut self, index: usize, value: i64) -> Option<()> {
        let stretch = self.stretch()?;
        *self.controls.get_mut(index)? = scaled(value, ONE, stretch)?;
        Some(())
    }

    /// em の単位の長さに大きい方の大きさを掛けた長さ (CVT の単位)。
    pub(super) fn largest_length(&self, units: i64) -> Option<i64> {
        scaled(units, self.ppem.wide.max(self.ppem.tall).checked_mul(PIXEL)?, self.upm)
    }

    /// 一本の幅に寄せる。
    pub(super) fn single_width(&self, distance: i64) -> Option<i64> {
        let State { single, single_cut_in, .. } = self.state;
        if single_cut_in > 0 && distance.checked_sub(single)?.checked_abs()? < single_cut_in {
            return if distance >= 0 { Some(single) } else { single.checked_neg() };
        }
        Some(distance)
    }

    /// SLOOP の回数を下ろして 1 に戻す。
    pub(super) const fn repeats(&mut self) -> i64 {
        std::mem::replace(&mut self.state.repeats, 1)
    }

    /// SHP・SHC・SHZ の基準の点の動き: 区域と番号と、射影の向きの動きを自由の向きにした値。
    pub(super) fn reference_shift(&self, first: bool) -> Option<(Zone, usize, Pair<i64>)> {
        let (side, which) = if first { (0, 1) } else { (1, 2) };
        let point = self.reference(which)?;
        let knot = self.knot(side, point)?;
        let moved = self.apart(self.state.projection, knot.now, knot.first)?;
        Some((*self.state.zones.get(side)?, point, self.displacement(moved)?))
    }
}
