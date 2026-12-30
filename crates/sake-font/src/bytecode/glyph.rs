//! 字ごとのプログラムの後の、点の置き方と送り幅。

use super::*;

impl<'a> Machine<'a> {
    /// 複合のグリフの部品 `part` の実行した輪郭 `contours` を、倍率を掛けて置いた輪郭。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 倍率の後に、大きさを掛けた位置 (部品が求めれば画素の境に丸める) を足した点 @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn placed(&self, contours: Vec<Vec<Point>>, part: &Part) -> Option<Vec<Vec<Point>>> {
        let (upm, size) = (self.upm, self.ppem);
        let Part { offset: [wide, tall], scale: [across, up], round, .. } = *part;
        let place = |offset: i16, ppem: i64| {
            let length = scaled(i64::from(offset), ppem.checked_mul(PIXEL)?, upm)?;
            if round { scaled(length, 1, PIXEL)?.checked_mul(PIXEL) } else { Some(length) }
        };
        let dx = match self.raster {
            Raster::ClearType(_) | Raster::Natural if round => Machine::fine_side(scaled(i64::from(wide), size.wide.checked_mul(PIXEL)?, upm)?)?,
            Raster::ClearType(_) | Raster::Natural | Raster::Bilevel | Raster::Grayscale => place(wide, size.wide)?,
        };
        let dy = place(tall, size.tall)?;
        let by = |value: i64, scale: i16| muldiv(value, i64::from(scale), UNIT);
        contours
            .into_iter()
            .map(|contour| contour.into_iter().map(|point| Some(Point { x: by(point.x, across)?.checked_add(dx)?, y: by(point.y, up)?.checked_add(dy)?, on: point.on })).collect())
            .collect()
    }

    /// 置いた部品の輪郭 `contours` (1/64 画素) に、複合のグリフの命令 `code` を実行した輪郭。`sides` は複合のグリフの送り幅の両端
    /// (em の単位)、`metrics` は USE_MY_METRICS の部品の両端 (1/64 画素)。
    ///
    /// # 契約
    /// - 拒む: [`Machine::fit`] の拒むものなら `None`
    /// - 後: 元の輪郭を置いた部品の座標とした、命令の実行の後の輪郭 @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn join(&mut self, contours: &[Vec<Point>], sides: [i64; 2], metrics: Option<[i64; 2]>, code: &'a [u8]) -> Option<Vec<Vec<Point>>> {
        self.knots.clear();
        self.ends.clear();
        for contour in contours {
            for point in contour {
                let at = Pair { wide: point.x, tall: point.y };
                self.knots.push(Knot { units: at, first: at, now: at, touched: Pair::default(), on: point.on });
            }
            self.ends.push(self.knots.len());
        }
        let ends = if let Some([start, end]) = metrics {
            [[start, start], [end, end]]
        } else {
            let [start, end] = sides;
            [self.composite_side(start)?, self.composite_side(end)?]
        };
        for [first, now] in ends {
            let along = |wide: i64| Pair { wide, tall: 0 };
            self.knots.push(Knot { units: along(now), first: along(first), now: along(now), touched: Pair::default(), on: true });
        }
        self.knots.extend([Knot::default(); 2]);
        self.composite = true;
        self.hinted(code)
    }

    /// prep が INSTCTRL でこの大きさのグリフの命令を止めたか。
    ///
    /// # 契約
    /// - 後: INSTCTRL の旗の 1 が立てば真 @test(a_prep_can_turn_the_glyph_programs_off)
    #[must_use]
    pub const fn inhibits_glyph_programs(&self) -> bool {
        self.control & 1 != 0
    }

    /// 最後に [`Machine::fit`] したグリフの送り幅の画素の数。
    ///
    /// # 契約
    /// - 拒む: まだ [`Machine::fit`] していないか、溢れれば `None`
    /// - 後: 送り幅の両端の今の間隔に最も近い画素の数 @test(the_advance_ends_move_with_the_instructions)
    #[must_use]
    pub fn advance(&self) -> Option<i32> {
        let [.., start, end, _, _] = self.knots.as_slice() else { return None };
        i32::try_from(scaled(end.now.wide.checked_sub(start.now.wide)?, 1, PIXEL)?).ok()
    }
}
