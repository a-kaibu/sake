//! 字の大きさと傾きから、輪郭の点を画素の位置へ写す。

use super::*;

/// 範囲を測る点の無い輪郭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoPoints;

/// フォントと要求から決まる大きさの情報。
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    /// フォントの表の値。
    pub(super) face: Face,
    /// 求める形。
    pub(super) asked: Asked,
    /// 大きさの比の分子。
    pub(super) num: i64,
    /// 大きさの比の分母 (負の lfHeight なら em、正ならセル)。
    pub(super) den: i64,
    /// 丸めた ppem (アウトラインの升目の 1 ピクセルあたり)。
    pub(super) ppem: i64,
    /// 上がり (フォントの単位)。
    pub(super) ascent: i64,
    /// 下がり (符号付き。フォントの単位)。
    pub(super) descent: i64,
}

impl Scale {
    /// フォントと求める形から大きさの情報を作る。
    ///
    /// # 契約
    /// - 拒む: upm かセルが正でなければ `None`
    /// - 後: 負の高さは em、正の高さはセルの大きさ @test(a_negative_height_asks_for_the_em_and_a_positive_one_for_the_cell)
    #[must_use]
    pub fn new(face: Face, asked: Asked) -> Option<Scale> {
        let upm = i64::from(face.upm);
        // 上がりと下がりとセル: OS/2 なら usWinAscent・usWinDescent、無ければ head の yMax・-yMin と hhea の差。
        let (ascent, descent, cell) = match face.windows {
            Some(os2) => {
                let a = i64::from(os2.win_ascent);
                let d = i64::from(os2.win_descent);
                (a, d, a.checked_add(d)?)
            }
            None => (i64::from(face.head_box.3), i64::from(face.head_box.1).checked_neg()?, i64::from(face.line.0).checked_sub(i64::from(face.line.1))?),
        };
        if upm <= 0 || cell <= 0 {
            return None;
        }
        let h = i64::from(asked.height);
        let (num, den) = if h < 0 { (h.checked_neg()?, upm) } else { (h, cell) };
        Some(Scale { face, asked, num, den, ppem: rnd(num.checked_mul(upm)?, den), ascent, descent })
    }

    /// フォントの単位の値をピクセルに (半分上に丸める)。
    pub(super) fn px(&self, v: i64) -> i64 {
        rnd(v.saturating_mul(self.num), self.den)
    }

    /// フォントの単位の値を丸めた ppem の 1/64 ピクセルに。
    pub(super) fn q(&self, v: i64) -> i64 {
        rnd(v.saturating_mul(self.ppem).saturating_mul(64), i64::from(self.face.upm))
    }

    /// グリフの点を 1/64 ピクセルに (斜体ならずらす)。
    pub(super) fn point(&self, x: i64, y: i64) -> (i64, i64) {
        let (qx, qy) = (self.q(x), self.q(y));
        if self.asked.italic {
            (qx.saturating_add(shear(qy)), qy)
        } else {
            (qx, qy)
        }
    }

    /// 丸めた ppem。
    #[must_use]
    pub const fn ppem(&self) -> i64 {
        self.ppem
    }

    /// 太字の合成なら真。
    #[must_use]
    pub const fn bold(&self) -> bool {
        self.asked.bold
    }

    /// 斜体の合成なら真。
    #[must_use]
    pub const fn italic(&self) -> bool {
        self.asked.italic
    }

    /// TEXTMETRIC のフォントによる欄 (高さ・上がり・下がり・内外の行間・平均と最大の幅・太さ・斜体の順)。
    ///
    /// # 契約
    /// - 拒む: 値があふれれば `None`
    /// - 後: 高さは上がりと下がりの和 @test(the_height_is_the_ascent_and_descent)
    #[must_use]
    pub fn metrics(&self, weight: u32) -> Option<[i64; 9]> {
        let (face, line) = (&self.face, self.face.line);
        let ascent = self.px(self.ascent);
        let descent = self.px(self.descent).max(0);
        let height = ascent.checked_add(descent)?;
        let line_gap = i64::from(line.2);
        let external = match face.windows {
            Some(_) => {
                let cell_gap = self.ascent.checked_add(self.descent)?.checked_sub(i64::from(line.0).checked_sub(i64::from(line.1))?)?;
                self.px((line_gap.checked_sub(cell_gap)?).max(0))
            }
            None => self.px(line_gap.max(0)),
        };
        let box_width = i64::from(face.head_box.2).checked_sub(i64::from(face.head_box.0))?;
        let bold = i64::from(self.asked.bold);
        // 平均の幅: OS/2 の xAvgCharWidth。0 ならフォントの矩形の半分。OS/2 が無ければ 3 分の 2。
        let average = match face.windows {
            Some(os2) if os2.average != 0 => self.px(i64::from(os2.average)),
            Some(_) => rnd(box_width.checked_mul(self.num)?, self.den.checked_mul(2)?),
            None => rnd(box_width.checked_mul(2)?.checked_mul(self.num)?, self.den.checked_mul(3)?),
        }
        .checked_add(bold)?;
        let max = self.px(box_width).checked_add(bold)?;
        let italic = if self.asked.italic { 255 } else { 0 };
        Some([height, ascent, descent, height.checked_sub(self.ppem)?, external, average, max, i64::from(weight), italic])
    }

    /// グリフの幅 (GetCharWidth32A・GetCharWidthI): advance を大きさで割って半分上に丸め、太字なら 1 を足す。
    ///
    /// # 契約
    /// - 拒む: あふれれば `None`
    /// - 後: 太字は advance が 0 でない文字だけ 1 広い @test(bold_widens_every_advance_but_the_empty_one)
    #[must_use]
    pub fn width(&self, advance: u16) -> Option<i64> {
        let w = self.px(i64::from(advance));
        if advance > 0 && self.asked.bold {
            w.checked_add(1)
        } else {
            Some(w)
        }
    }

    /// 輪郭の横の範囲。上がりと下がりの外の輪郭は `None`。
    ///
    /// # 契約
    /// - 拒む: 斜体で点の無い輪郭は `NoPoints`
    /// - 後: 斜体でなければ境界の矩形の横、斜体ならずらした点の範囲 @test(an_upright_reach_is_the_scaled_bounds)
    ///
    /// # Errors
    /// 斜体で点の無い輪郭。
    pub fn reach(&self, glyph: Contours<'_>) -> Result<Option<Reach>, NoPoints> {
        let (x0, y0, x1, y1) = (i64::from(glyph.bounds.0), i64::from(glyph.bounds.1), i64::from(glyph.bounds.2), i64::from(glyph.bounds.3));
        if y1 < self.descent.wrapping_neg() || y0 > self.ascent {
            return Ok(None);
        }
        if !self.asked.italic {
            return Ok(Some(Reach { low: self.q(x0), high: self.q(x1) }));
        }
        let mut lo = i64::MAX;
        let mut hi = i64::MIN;
        for contour in glyph.points {
            for &(px, py) in contour {
                let (qx, _) = self.point(i64::from(px), i64::from(py));
                lo = lo.min(qx);
                hi = hi.max(qx);
            }
        }
        if lo == i64::MAX { Err(NoPoints) } else { Ok(Some(Reach { low: lo, high: hi })) }
    }

    /// 進み `width` の文字が列 `columns` を黒く塗るときの 3 つの値。
    ///
    /// # 契約
    /// - 拒む: あふれれば `None`
    /// - 後: 3 つの和は、黒い部分が 1 以上なら進みと同じ。太字は黒い部分が 1 広い @test(the_three_widths_add_up_to_the_advance)
    #[must_use]
    pub fn abc(&self, width: i64, columns: Columns) -> Option<Abc> {
        let Columns { left: a, right } = columns;
        let b = right.checked_sub(a)?.max(1).checked_add(i64::from(self.asked.bold))?;
        Some(Abc { a, b, c: width.checked_sub(a)?.checked_sub(b)? })
    }

    /// グリフの黒い箱と TextOut の描く行の範囲: ベースラインの下の下がり (符号付き) から上がりまで。
    ///
    /// # 契約
    /// - 後: (下行の限界、上行の限界) @test(the_height_is_the_ascent_and_descent)
    #[must_use]
    pub fn clip_rows(&self) -> (i64, i64) {
        (self.px(self.descent).wrapping_neg(), self.px(self.ascent))
    }

    /// 矩形のグリフが灯す画素 (升目の座標。ベースラインから上向きの y)。
    ///
    /// # 契約
    /// - 後: 灯す画素の集合 (走査変換できなければ `None`) @test(an_upright_box_lights_the_pixels_whose_centres_it_holds)
    #[must_use]
    pub fn pixels(&self, boxes: &Boxes) -> Option<Vec<(i64, i64)>> {
        Some(pixels_mono(self, &boxes.0)?.into_keys().collect())
    }

    /// GetGlyphOutlineA (GGO_BITMAP) の答えの、ビットマップと黒い箱と原点。ビットマップは上から下の行で、行は DWORD に揃える。
    /// 黒い箱は行が上がりと下がりの範囲に収まる部分。
    ///
    /// # 契約
    /// - 拒む: 走査変換できないグリフ、行が全部範囲の外、大きさがあふれるなら `None`
    /// - 後: 画素が無ければ黒い箱 1x1 でビットマップ無し。他は灯る画素の数だけビットが立つ @test(the_bitmap_holds_one_bit_for_each_lit_pixel)
    #[must_use]
    pub fn bitmap(&self, boxes: &Boxes) -> Option<Bitmap> {
        let v = pixels_mono(self, &boxes.0)?;
        let Some(&(x, y)) = v.keys().next() else {
            // 空のグリフ: 黒い箱 1x1、ビットマップ無し。
            return Some(Bitmap { width: 1, rows: 1, left: 0, top: 0, bits: Vec::new() });
        };
        // ビットマップには全画素を含め、黒い箱の高さと原点には行の範囲内だけを使う。
        let (lo, hi) = self.clip_rows();
        let (mut x0, mut x1, mut y0, mut y1) = (x, x, y, y);
        let (mut r0, mut r1) = (i64::MAX, i64::MIN);
        for &(i, j) in v.keys() {
            x0 = x0.min(i);
            x1 = x1.max(i);
            y0 = y0.min(j);
            y1 = y1.max(j);
            if (lo..hi).contains(&j) {
                r0 = r0.min(j);
                r1 = r1.max(j);
            }
        }
        if r0 > r1 {
            return None;
        }
        // 画素は (x0..=x1, y0..=y1) の中なので、幅・行・位置はどれも 0 以上。あふれる大きさは字形にしない。
        let w = x1.checked_sub(x0)?.checked_add(1)?;
        let stride = w.checked_add(31)?.checked_div(32)?.checked_mul(4)?;
        let rows = y1.checked_sub(y0)?.checked_add(1)?;
        let mut bytes = vec![0u8; usize::try_from(stride.checked_mul(rows)?).ok()?];
        for &(i, j) in v.keys() {
            let at = usize::try_from(y1.checked_sub(j)?.checked_mul(stride)?).ok()?;
            let bit = i.checked_sub(x0)?;
            let slot = at.checked_add(usize::try_from(bit.checked_div(8)?).ok()?)?;
            let b = bytes.get_mut(slot)?;
            *b |= 0x80u8.checked_shr(u32::try_from(bit.checked_rem(8)?).ok()?)?;
        }
        Some(Bitmap { width: w, rows: r1.checked_sub(r0)?.checked_add(1)?, left: x0, top: r1.wrapping_add(1), bits: bytes })
    }
}
