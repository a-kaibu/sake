//! 点を動かす命令。

use super::*;

impl Machine<'_> {
    /// MDRP: 下ろした点を、基準の点 0 から元の輪郭の距離 (丸めと最小の距離を `flags` で選ぶ) の所へ動かす。
    #[flux_rs::spec(fn(&mut Self, u8) -> Option<()>)]
    fn move_direct(&mut self, flags: u8) -> Option<()> {
        let point = self.index()?;
        let base = self.reference(0)?;
        let (from, knot) = (self.knot(0, base)?, self.knot(1, point)?);
        let original = self.single_width(self.original_apart(knot, from, self.shadowed(0, 1)?)?)?;
        let distance = self.bounded(original, original, flags)?;
        let now = self.now_apart(knot, from)?;
        self.travel(1, point, distance.checked_sub(now)?)?;
        if self.subpixel_across() {
            self.along(base, point)?;
        }
        self.follow(base, point, flags);
        Some(())
    }

    /// MDRP と MIRP の丸めと最小の距離。`sign` は最小の距離の向きを決める元の距離。
    fn bounded(&self, distance: i64, sign: i64, flags: u8) -> Option<i64> {
        let mut distance = if flags & 0x04 == 0 { distance } else { self.rounded(distance)? };
        if flags & 0x08 != 0 {
            let minimum = self.minimum();
            if sign >= 0 {
                distance = distance.max(minimum);
            } else {
                distance = distance.min(minimum.checked_neg()?);
            }
        }
        Some(distance)
    }

    /// MDRP・MIRP の後の基準の点。
    #[flux_rs::spec(fn(&mut Self, usize, usize, u8))]
    const fn follow(&mut self, base: usize, point: usize, flags: u8) {
        self.state.references = [if flags & 0x10 == 0 { base } else { point }, base, point];
    }

    /// MIRP: 下ろした点を、基準の点 0 から CVT の距離の所へ動かす。
    #[flux_rs::spec(fn(&mut Self, u8) -> Option<()>)]
    fn move_indirect(&mut self, flags: u8) -> Option<()> {
        let (entry, point) = (self.pop()?, self.index()?);
        // CVT の番号 -1 は値 0 (FreeType)。
        let value = if entry == -1 { 0 } else { self.control_value(usize::try_from(entry).ok()?)? };
        let mut value = self.single_width(value)?;
        let base = self.reference(0)?;
        let from = self.knot(0, base)?;
        if *self.state.zones.get(1)? == Zone::Twilight {
            let free = self.state.freedom;
            let knot = self.knot_mut(1, point)?;
            knot.first = Pair { wide: from.first.wide.checked_add(muldiv(value, free.x, UNIT)?)?, tall: from.first.tall.checked_add(muldiv(value, free.y, UNIT)?)? };
            knot.now = knot.first;
        }
        let knot = self.knot(1, point)?;
        let original = self.apart(self.state.dual, knot.first, from.first)?;
        let now = self.now_apart(knot, from)?;
        if self.state.auto_flip && (original < 0) != (value < 0) {
            value = value.checked_neg()?;
        }
        // ClearType の横の実行では、丸めない MIRP も CVT に寄せる幅の上限を見る。
        if (flags & 0x04 != 0 || self.subpixel_across()) && value.checked_sub(original)?.checked_abs()? > self.cut_in() {
            value = original;
        }
        let distance = self.bounded(value, original, flags)?;
        self.travel(1, point, distance.checked_sub(now)?)?;
        if self.subpixel_across() {
            let thick = self.is_thick(base, point, flags & 3)?;
            self.link(base, point, thick)?;
        }
        self.follow(base, point, flags);
        Some(())
    }

    /// 点を決まった所へ置く命令。
    #[flux_rs::spec(fn(&mut Self, Put) -> Option<()>)]
    pub(super) fn put(&mut self, op: Put) -> Option<()> {
        match op {
            Put::MoveDirect(flags) => self.move_direct(flags)?,
            Put::MoveIndirect(flags) => self.move_indirect(flags)?,
            Put::MoveDirectAbsolute { rounded } => {
                let point = self.index()?;
                let distance = if rounded {
                    let knot = self.knot(0, point)?;
                    let now = self.project(self.state.projection, knot.now.wide, knot.now.tall)?;
                    self.rounded(now)?.checked_sub(now)?
                } else {
                    0
                };
                self.travel(0, point, distance)?;
                *self.state.references.get_mut(0)? = point;
                *self.state.references.get_mut(1)? = point;
            }
            Put::MoveIndirectAbsolute { rounded } => {
                let (entry, point) = (self.index()?, self.index()?);
                let mut distance = self.control_value(entry)?;
                if *self.state.zones.first()? == Zone::Twilight {
                    let free = self.state.freedom;
                    let knot = self.knot_mut(0, point)?;
                    knot.first = Pair { wide: muldiv(distance, free.x, UNIT)?, tall: muldiv(distance, free.y, UNIT)? };
                    knot.now = knot.first;
                }
                let knot = self.knot(0, point)?;
                let now = self.project(self.state.projection, knot.now.wide, knot.now.tall)?;
                if rounded {
                    if distance.checked_sub(now)?.checked_abs()? > self.cut_in() {
                        distance = now;
                    }
                    distance = self.rounded(distance)?;
                }
                self.travel(0, point, distance.checked_sub(now)?)?;
                *self.state.references.get_mut(0)? = point;
                *self.state.references.get_mut(1)? = point;
            }
            Put::MoveStack { set } => {
                let (distance, point) = (self.pop()?, self.index()?);
                let base = self.reference(0)?;
                if *self.state.zones.get(1)? == Zone::Twilight {
                    let origin = self.knot(0, base)?.first;
                    self.knot_mut(1, point)?.first = origin;
                    self.travel_original(1, point, distance)?;
                    let knot = self.knot_mut(1, point)?;
                    knot.now = knot.first;
                }
                let now = self.now_apart(self.knot(1, point)?, self.knot(0, base)?)?;
                self.travel(1, point, distance.checked_sub(now)?)?;
                if self.subpixel_across() {
                    let thick = self.is_thick(base, point, 0)?;
                    self.link(base, point, thick)?;
                }
                self.follow(base, point, if set { 0x10 } else { 0 });
            }
            Put::AlignReference => {
                let base = self.reference(0)?;
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    let now = self.now_apart(self.knot(1, point)?, self.knot(0, base)?)?;
                    self.travel(1, point, now.checked_neg()?)?;
                    if self.subpixel_across() {
                        self.along(base, point)?;
                    }
                }
            }
            Put::AlignPoints => {
                let (two, one) = (self.index()?, self.index()?);
                let half = self.now_apart(self.knot(0, two)?, self.knot(1, one)?)? / 2;
                self.travel(1, one, half)?;
                self.travel(0, two, half.checked_neg()?)?;
            }
            Put::Intersect => self.intersect()?,
            Put::SetCoordinate => {
                let (value, point) = (self.pop()?, self.index()?);
                let knot = self.knot(2, point)?;
                let now = self.project(self.state.projection, knot.now.wide, knot.now.tall)?;
                self.travel(2, point, value.checked_sub(now)?)?;
                if *self.state.zones.get(2)? == Zone::Twilight {
                    let knot = self.knot_mut(2, point)?;
                    knot.first = knot.now;
                }
            }
        }
        Some(())
    }
}
