//! ほかの点に合わせて動かす命令。

use super::*;

impl Machine<'_> {
    /// ISECT: 二つの線の交点に点を置く。線がほぼ平行なら四つの端の真ん中。
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    pub(super) fn intersect(&mut self) -> Option<()> {
        let (b_end, b_start, a_end, a_start, point) = (self.index()?, self.index()?, self.index()?, self.index()?, self.index()?);
        let (a0, a1) = (self.knot(1, a_start)?.now, self.knot(1, a_end)?.now);
        let (b0, b1) = (self.knot(0, b_start)?.now, self.knot(0, b_end)?.now);
        let less = |to: i64, from: i64| to.checked_sub(from);
        let (dax, day) = (less(a1.wide, a0.wide)?, less(a1.tall, a0.tall)?);
        let (dbx, dby) = (less(b1.wide, b0.wide)?, less(b1.tall, b0.tall)?);
        let (dx, dy) = (less(b0.wide, a0.wide)?, less(b0.tall, a0.tall)?);
        let sum = |x: i64, y: i64, u: i64, v: i64| muldiv(x, y, 64)?.checked_add(muldiv(u, v, 64)?);
        let cross = sum(dax, dby.checked_neg()?, day, dbx)?;
        let dot = sum(dax, dbx, day, dby)?;
        let meet = if cross.checked_abs()?.checked_mul(19)? >= dot.checked_abs()? && cross != 0 {
            let along = sum(dx, dby.checked_neg()?, dy, dbx)?;
            Pair { wide: a0.wide.checked_add(muldiv(along, dax, cross)?)?, tall: a0.tall.checked_add(muldiv(along, day, cross)?)? }
        } else {
            let middle = |p: i64, q: i64, r: i64, s: i64| Some(p.checked_add(q)?.checked_add(r.checked_add(s)?)? / 4);
            Pair { wide: middle(a0.wide, a1.wide, b0.wide, b1.wide)?, tall: middle(a0.tall, a1.tall, b0.tall, b1.tall)? }
        };
        let knot = self.knot_mut(2, point)?;
        knot.now = meet;
        knot.touched = Pair { wide: true, tall: true };
        if self.subpixel_across() {
            self.between(point, b_end, b_start)?;
        }
        Some(())
    }

    /// 基準の点の動きだけ点を動かす命令。
    #[flux_rs::spec(fn(&mut Self, Carry) -> Option<()>)]
    pub(super) fn carry(&mut self, op: Carry) -> Option<()> {
        match op {
            Carry::Points { first } => {
                let (_, base, by) = self.reference_shift(first)?;
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    self.shift(2, point, by)?;
                    if self.subpixel_across() {
                        self.link(base, point, false)?;
                    }
                }
            }
            Carry::Contour { first } => {
                let contour = self.index()?;
                let (zone, base, by) = self.reference_shift(first)?;
                let same = *self.state.zones.get(2)? == zone;
                let (from, end) = match *self.state.zones.get(2)? {
                    Zone::Twilight => ((contour == 0).then_some(0)?, self.twilight.len()),
                    Zone::Glyph => (
                        match contour.checked_sub(1) {
                            Some(before) => *self.ends.get(before)?,
                            None => 0,
                        },
                        *self.ends.get(contour)?,
                    ),
                };
                for point in (from..end).filter(|point| !same || *point != base) {
                    self.shift(2, point, by)?;
                }
            }
            Carry::Zone { first } => {
                let target = self.zone()?;
                let (zone, base, by) = self.reference_shift(first)?;
                let end = match target {
                    Zone::Twilight => self.twilight.len(),
                    Zone::Glyph => self.ends.last().copied().absent(Absent::NotFound, 0),
                };
                for (at, knot) in self.points_mut(target).get_mut(..end)?.iter_mut().enumerate() {
                    if target != zone || at != base {
                        knot.now.wide = knot.now.wide.checked_add(by.wide)?;
                        knot.now.tall = knot.now.tall.checked_add(by.tall)?;
                    }
                }
            }
            Carry::Pixels => {
                let distance = self.pop()?;
                let free = self.state.freedom;
                let by = Pair { wide: muldiv(distance, free.x, UNIT)?, tall: muldiv(distance, free.y, UNIT)? };
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    if !self.widens(point, by.wide)? && self.pushes(point)? {
                        self.shift(2, point, by)?;
                    }
                }
            }
        }
        Some(())
    }

    /// 点を測り、直し、補う命令。
    #[flux_rs::spec(fn(&mut Self, Adjust) -> Option<()>)]
    pub(super) fn adjust(&mut self, op: Adjust) -> Option<()> {
        match op {
            Adjust::Untouch => {
                let point = self.index()?;
                let free = self.state.freedom;
                let knot = self.knot_mut(0, point)?;
                knot.touched.wide &= free.x == 0;
                knot.touched.tall &= free.y == 0;
            }
            Adjust::Untouched(axis) => {
                if matches!(axis, Axis::X) {
                    self.adjust_across()?;
                }
                if let Some(glyph) = self.glyph.as_mut() {
                    match axis {
                        Axis::X => glyph.filled_across = true,
                        Axis::Y => glyph.filled_up = true,
                    }
                }
                self.fill(axis)?;
            }
            Adjust::Interpolate => self.interpolate()?,
            Adjust::Coordinate { original } => {
                let point = self.index()?;
                let knot = self.knot(2, point)?;
                let value = if original {
                    self.project(self.state.dual, knot.first.wide, knot.first.tall)?
                } else {
                    self.project(self.state.projection, knot.now.wide, knot.now.tall)?
                };
                self.stack.push(value);
            }
            Adjust::Measure { original } => {
                let (top, below) = (self.index()?, self.index()?);
                let (to, from) = (self.knot(0, below)?, self.knot(1, top)?);
                let distance = if original { self.original_apart(to, from, self.shadowed(0, 1)?)? } else { self.now_apart(to, from)? };
                self.stack.push(distance);
            }
            Adjust::DeltaPoint { step } => self.delta(step, Delta::Point)?,
            Adjust::FlipPoints => {
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    let knot = self.knots.get_mut(point)?;
                    knot.on = !knot.on;
                }
            }
            Adjust::FlipRange { on } => {
                let (last, first) = (self.index()?, self.index()?);
                for knot in self.knots.get_mut(first..last.checked_add(1)?)? {
                    knot.on = on;
                }
            }
        }
        Some(())
    }

    /// IP: 下ろした点を、基準の点 1 と 2 の元の間隔の比を保つ所へ動かす。
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    fn interpolate(&mut self) -> Option<()> {
        let (one, two) = (self.reference(1)?, self.reference(2)?);
        let twilight = self.shadowed(0, 1)? || *self.state.zones.get(2)? == Zone::Twilight;
        let (low, high) = (self.knot(0, one)?, self.knot(1, two)?);
        // 元の間隔は、字の区域では大きさを掛ける前の em の単位で測る (比だけを使う)。
        let original = |machine: &Self, to: Knot| {
            let (end, start) = if twilight { (to.first, low.first) } else { (to.units, low.units) };
            machine.apart(machine.state.dual, end, start)
        };
        let whole = original(self, high)?;
        let span = self.now_apart(high, low)?;
        for _ in 0..self.repeats() {
            let point = self.index()?;
            let knot = self.knot(2, point)?;
            let part = original(self, knot)?;
            let target = match whole {
                0 => self.original_apart(knot, low, twilight)?,
                _ => muldiv(part, span, whole)?,
            };
            let now = self.now_apart(knot, low)?;
            self.travel(2, point, target.checked_sub(now)?)?;
            if self.subpixel_across() {
                self.between(point, one, two)?;
            }
        }
        Some(())
    }

    /// IUP: 輪郭ごとに、触っていない点を、輪郭の上で前後の触った点の間に補間する。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 触った点の無い輪郭はそのまま。触っていない点は、元の座標が前後の触った点の間なら比を保つ所へ、外なら近い方と同じだけ動かした @test(the_untouched_points_keep_their_proportion)
    #[flux_rs::spec(fn(&mut Self, Axis) -> Option<()>)]
    fn fill(&mut self, axis: Axis) -> Option<()> {
        let mut from = 0;
        for end in self.ends.clone() {
            let contour = self.knots.get_mut(from..end)?;
            from = end;
            let mut touched = Vec::new();
            for (at, knot) in contour.iter().enumerate() {
                if knot.touched.along(axis) {
                    touched.push(at);
                }
            }
            for (order, &before) in touched.iter().enumerate() {
                let after = *touched.get(order.checked_add(1)?).or(touched.first())?;
                let ends = (*contour.get(before)?, *contour.get(after)?);
                let mut at = before;
                loop {
                    at = at.checked_add(1).filter(|next| *next < contour.len()).absent(Absent::PastEnd, 0);
                    if at == after {
                        break;
                    }
                    let knot = contour.get_mut(at)?;
                    *knot.now.along_mut(axis) = between(knot, &ends.0, &ends.1, axis)?;
                }
            }
        }
        Some(())
    }
}
