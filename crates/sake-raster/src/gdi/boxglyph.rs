//! 登録した TrueType のフォント (グリフが矩形) の大きさ・計測・走査変換。
//!
//! 規則は全て Windows 実機 (guest/gdifont.golden、kikizake の golden text-32 とも一致) で測った:
//! - 大きさの決め方: lfHeight が 0 なら -16、負なら em の大きさ (フォントの単位の upm 分の -h)、正なら
//!   セル (usWinAscent + usWinDescent。OS/2 が無ければ yMax - yMin でなく hhea の ascender - descender) の大きさ。
//!   フォントの単位は大きさを掛けて upm (かセル) で割って半分上に丸める。ppem (アウトラインの升目) は
//!   丸めた整数のピクセル。
//! - 上がりと下がり: OS/2 なら usWinAscent と usWinDescent (符号付き)、無ければ head の yMax と -yMin。
//! - 文字の幅は advance を大きさで割って半分上に丸め、太字の合成 (太さ 700) なら advance が 0 でなければ 1 を足す。
//! - 文字間隔は 1 文字ごとに足すが、負にしても幅は 1 を残す (幅 0 の文字は 0 のまま)。
//! - グリフの走査変換: アウトラインを丸めた ppem の 1/64 ピクセルの升目に置き、画素の真ん中が辺を含めて
//!   入れば灯す。走査線が画素の真ん中の間で矩形を横切るときはドロップアウトの画素を灯す (kikizake の
//!   GDI.TEXT.BITMAP と同じ規則)。斜体の合成は y に 0x5700/2^16 を掛けたずらし。
//! - 太字の合成は各画素に左の隣の値を足す (mono なら 1 まで)。

use crate::division::{ceil_div, floor_div};

/// n / d を半分上に丸める (d > 0)。
fn rnd(n: i64, d: i64) -> i64 {
    floor_div(n.saturating_mul(2).saturating_add(d), d.saturating_mul(2))
}

/// OS/2 表の縦と幅の値。
#[derive(Clone, Copy, Debug)]
pub struct Windows {
    /// usWinAscent。
    pub win_ascent: u16,
    /// usWinDescent。
    pub win_descent: u16,
    /// xAvgCharWidth。
    pub average: i16,
}

/// 大きさを決めるフォントの表の値。
#[derive(Clone, Copy, Debug)]
pub struct Face {
    /// head の unitsPerEm。
    pub upm: u16,
    /// head の xMin・yMin・xMax・yMax。
    pub head_box: (i16, i16, i16, i16),
    /// hhea の ascender・descender・lineGap。
    pub line: (i16, i16, i16),
    /// OS/2 表。
    pub windows: Option<Windows>,
}

/// 論理フォントの求める形。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 符号付きの lfHeight (0 は呼ぶ側が直した値)。
    pub height: i32,
    /// 太字の合成なら真。
    pub bold: bool,
    /// 斜体の合成なら真。
    pub italic: bool,
}

/// フォントと要求から決まる大きさの情報。
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    /// フォントの表の値。
    face: Face,
    /// 求める形。
    asked: Asked,
    /// 大きさの比の分子。
    num: i64,
    /// 大きさの比の分母 (負の lfHeight なら em、正ならセル)。
    den: i64,
    /// 丸めた ppem (アウトラインの升目の 1 ピクセルあたり)。
    ppem: i64,
    /// 上がり (フォントの単位)。
    ascent: i64,
    /// 下がり (符号付き。フォントの単位)。
    descent: i64,
}

/// 斜体の合成のずらし: 1/64 ピクセルの y (上向き) に 0x5700 / 2^16 を掛けて、半分を遠くに丸める。
fn shear(y: i64) -> i64 {
    let p = y.saturating_mul(0x5700);
    p.saturating_add(0x8000).saturating_sub(i64::from(p < 0)) >> 16
}

/// 列の範囲 (両端を含まない右端)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    /// 左端の列。
    pub left: i64,
    /// 右端の次の列。
    pub right: i64,
}

/// GetCharABCWidths の 3 つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Abc {
    /// 左の余白。
    pub a: i64,
    /// 黒い部分の幅。
    pub b: i64,
    /// 右の余白。
    pub c: i64,
}

/// グリフの輪郭の横の範囲 (1/64 ピクセル)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// 左端。
    pub low: i64,
    /// 右端。
    pub high: i64,
}

/// 輪郭の境界の矩形と点。
#[derive(Clone, Copy, Debug)]
pub struct Contours<'a> {
    /// xMin・yMin・xMax・yMax。
    pub bounds: (i16, i16, i16, i16),
    /// 輪郭ごとの点。
    pub points: &'a [Vec<(i16, i16)>],
}

impl Scale {
    /// フォントと求める形から大きさの情報を作る。
    ///
    /// # 契約
    /// - 拒む: upm かセルが正でなければ `None`
    /// - 後: 負の高さは em、正の高さはセルの大きさ @test(a_negative_height_asks_for_the_em_and_a_positive_one_for_the_cell)
    #[must_use]
    ///
    /// 篩型で絞らない: 表の値はどれでも (拒むか比を作るだけ)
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
    fn px(&self, v: i64) -> i64 {
        rnd(v.saturating_mul(self.num), self.den)
    }

    /// フォントの単位の値を丸めた ppem の 1/64 ピクセルに。
    fn q(&self, v: i64) -> i64 {
        rnd(v.saturating_mul(self.ppem).saturating_mul(64), i64::from(self.face.upm))
    }

    /// グリフの点を 1/64 ピクセルに (斜体ならずらす)。
    fn point(&self, x: i64, y: i64) -> (i64, i64) {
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
    ///
    /// 篩型で絞らない: 太さはどの値でも (写すだけ)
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
    ///
    /// 篩型で絞らない: advance はどの値でも (比を掛けるだけ)
    pub fn width(&self, advance: u16) -> Option<i64> {
        let w = self.px(i64::from(advance));
        if advance > 0 && self.asked.bold {
            w.checked_add(1)
        } else {
            Some(w)
        }
    }

    /// 輪郭の横の範囲。上がりと下がりの外の輪郭は `Ok(None)`。
    ///
    /// # 契約
    /// - 拒む: 斜体で点の無い輪郭は `None`
    /// - 後: 斜体でなければ境界の矩形の横、斜体ならずらした点の範囲 @test(an_upright_reach_is_the_scaled_bounds)
    #[must_use]
    ///
    /// 篩型で絞らない: 点はどの値でも (比を掛けるだけ)
    pub fn reach(&self, glyph: Contours<'_>) -> Option<Option<Reach>> {
        let (x0, y0, x1, y1) = (i64::from(glyph.bounds.0), i64::from(glyph.bounds.1), i64::from(glyph.bounds.2), i64::from(glyph.bounds.3));
        if y1 < self.descent.wrapping_neg() || y0 > self.ascent {
            return Some(None);
        }
        if !self.asked.italic {
            return Some(Some(Reach { low: self.q(x0), high: self.q(x1) }));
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
        (lo != i64::MAX).then_some(Some(Reach { low: lo, high: hi }))
    }

    /// 進み `width` の文字が列 `columns` を黒く塗るときの 3 つの値。
    ///
    /// # 契約
    /// - 拒む: あふれれば `None`
    /// - 後: 3 つの和は、黒い部分が 1 以上なら進みと同じ。太字は黒い部分が 1 広い @test(the_three_widths_add_up_to_the_advance)
    #[must_use]
    ///
    /// 篩型で絞らない: 値はどれでも (引き算をするだけ)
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
    ///
    /// 篩型で絞らない: 表を引くだけ
    pub fn clip_rows(&self) -> (i64, i64) {
        (self.px(self.descent).wrapping_neg(), self.px(self.ascent))
    }

    /// 矩形のグリフが灯す画素 (升目の座標。ベースラインから上向きの y)。
    ///
    /// # 契約
    /// - 後: 灯す画素の集合 (走査変換できなければ `None`) @test(an_upright_box_lights_the_pixels_whose_centres_it_holds)
    #[must_use]
    ///
    /// 篩型で絞らない: 矩形はどの値でも (走査するだけ)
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
    ///
    /// 篩型で絞らない: 矩形はどの値でも (走査して詰めるだけ)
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

/// GGO_BITMAP のビットマップと黒い箱。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 黒い箱の幅。
    pub width: i64,
    /// 黒い箱の高さ。
    pub rows: i64,
    /// 原点の x。
    pub left: i64,
    /// 原点の y。
    pub top: i64,
    /// ビットマップ (上から下の行で DWORD に揃える)。
    pub bits: Vec<u8>,
}

/// 矩形のグリフの矩形の列 (x0, y0, x1, y1)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Boxes(Vec<(i64, i64, i64, i64)>);

impl Boxes {
    /// 輪郭が角を時計回りに回る矩形だけなら、その列 (このフォントのグリフは全て矩形)。
    ///
    /// # 契約
    /// - 後: 矩形でない輪郭があれば `None` @test(only_clockwise_rectangles_are_boxes)
    #[must_use]
    ///
    /// 篩型で絞らない: 点はどの値でも (形を見るだけ)
    pub fn new(contours: &[Vec<(i16, i16)>]) -> Option<Boxes> {
        let mut out = Vec::new();
        for c in contours {
            match c.as_slice() {
                [(x0, y0), (xa, y1), (x1, yb), (xc, yc)] if *xa == *x0 && *yb == *y1 && *xc == *x1 && *yc == *y0 && x0 < x1 && y0 < y1 => {
                    out.push((i64::from(*x0), i64::from(*y0), i64::from(*x1), i64::from(*y1)));
                }
                _ => return None,
            }
        }
        Some(Boxes(out))
    }
}

/// グリフの矩形が k 倍細かい升目で灯す画素の集合: アウトラインを丸めた ppem の 1/64 ピクセルに置いて
/// k 倍し、画素の真ん中が辺を含めて入れば灯す。走査線が画素の真ん中の間で矩形を横切るときは
/// ドロップアウトの画素を灯す (ただし横切りのもう片方が灯っていれば灯さない)。
///
/// # 契約
/// - 前: k は正
/// - 拒む: なし
/// - 後: 升目の画素の集合 (両方向で画素の真ん中の間の矩形があれば `None`) @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn samples(z: &Scale, rs: &[(i64, i64, i64, i64)], k: i64) -> Option<sake_ordered::BTreeSet<(i64, i64)>> {
    if z.asked.italic {
        return slanted(z, rs, k);
    }
    let q = |v: i64| z.q(v).wrapping_mul(k);
    let rs: Vec<(i64, i64, i64, i64)> = rs.iter().map(|&(a, b, c, d)| (q(a), q(b), q(c), q(d))).collect();
    let mut lit = sake_ordered::BTreeSet::new();
    let (Some(mx), Some(my)) = (rs.iter().map(|x| x.0).min(), rs.iter().map(|x| x.1).min()) else {
        return Some(lit);
    };
    let (bx, by) = (ceil_div(mx.wrapping_sub(32), 64), ceil_div(my.wrapping_sub(32), 64));
    // 横切りのドロップアウトの画素ともう片方: 矩形の辺のある画素の真ん中より左なら右の画素がドロップアウト、
    // 黒い箱 (左辺を半分下に丸めた) より前なら左右が入れ替わる。
    let drop = |lo: i64, b: i64| {
        let p = floor_div(lo.wrapping_sub(32), 64);
        if p < b { (p.wrapping_add(1), p) } else { (p, p.wrapping_add(1)) }
    };
    let mut across = Vec::new();
    let mut down = Vec::new();
    for &(x0, y0, x1, y1) in &rs {
        let cols: Vec<i64> = (ceil_div(x0.wrapping_sub(32), 64)..=floor_div(x1.wrapping_sub(32), 64)).collect();
        let rows: Vec<i64> = (ceil_div(y0.wrapping_sub(32), 64)..=floor_div(y1.wrapping_sub(32), 64)).collect();
        for &i in &cols {
            for &j in &rows {
                lit.insert((i, j));
            }
        }
        match (cols.is_empty(), rows.is_empty()) {
            (false, false) => {}
            (true, false) => across.extend(rows.iter().map(|&j| (drop(x0, bx), j))),
            (false, true) => down.extend(cols.iter().map(|&i| (i, drop(y0, by)))),
            // 両方向で画素の真ん中の間の矩形: 測っていない
            (true, true) => return None,
        }
    }
    // ドロップアウトはもう片方が灯っていれば灯さない: 行の横切りは走査線の画素だけを見て、
    // 列の横切りはそれと行のドロップアウトを見る。
    let spans = lit.clone();
    for ((p, o), j) in across {
        if !spans.contains(&(o, j)) {
            lit.insert((p, j));
        }
    }
    let rows = lit.clone();
    for (i, (p, o)) in down {
        if !rows.contains(&(i, o)) {
            lit.insert((i, p));
        }
    }
    Some(lit)
}

/// 斜体の合成の平行四辺形が灯す画素: 矩形の角を丸めた ppem の 1/64 ピクセルでずらして k 倍し、
/// 画素の真ん中が辺を含めて入れば灯す。ドロップアウトは TrueType の simple dropout control の規則 3 に
/// 従う: 走査線が画素の真ん中を外す行では両方の交差が同じ中心間の線分に入れば左の画素を、
/// 列の中心を結ぶ垂直線分に両方の交点が入れば下の画素を灯す (どちらも両端が灯っていないとき)。
///
/// # 契約
/// - 前: k は正
/// - 拒む: なし
/// - 後: 升目の画素の集合 (高さの無い線は `None`) @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn slanted(z: &Scale, rs: &[(i64, i64, i64, i64)], k: i64) -> Option<sake_ordered::BTreeSet<(i64, i64)>> {
    let mut lit = sake_ordered::BTreeSet::new();
    let mut paras = Vec::new();
    for &(x0, y0, x1, y1) in rs {
        let ((a0, b0), (a1, b1)) = (z.point(x0, y0), z.point(x0, y1));
        let (c0, c1) = (z.point(x1, y0).0, z.point(x1, y1).0);
        let (a0, a1, c0, c1, b0, b1) = (a0.wrapping_mul(k), a1.wrapping_mul(k), c0.wrapping_mul(k), c1.wrapping_mul(k), b0.wrapping_mul(k), b1.wrapping_mul(k));
        let (dx, dy) = (a1.wrapping_sub(a0), b1.wrapping_sub(b0));
        if dy == 0 {
            // この升目で高さの無い線: ドロップアウトは測っていない
            return None;
        }
        paras.push((a0, b0, a1, b1, c0, c1));
        // 横の辺の y における x: x0 + dx (y - y0) / dy (dy を分母とする分数のまま)
        for j in ceil_div(b0.wrapping_sub(32), 64)..=floor_div(b1.wrapping_sub(32), 64) {
            let y = 64i64.wrapping_mul(j).wrapping_add(32);
            let (ln, rn) = (
                a0.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(y.wrapping_sub(b0))),
                c0.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(y.wrapping_sub(b0))),
            );
            // 画素 i の真ん中 64 i + 32 が [ln / dy, rn / dy] に入るもの
            let (i0, i1) = (ceil_div(ln.wrapping_sub(32i64.wrapping_mul(dy)), 64i64.wrapping_mul(dy)), floor_div(rn.wrapping_sub(32i64.wrapping_mul(dy)), 64i64.wrapping_mul(dy)));
            if i0 > i1 {
                // 走査線が画素の真ん中を外す行のドロップアウト: 両方の交差が同じ中心間の線分に入るなら、
                // その左の画素を灯す (simple dropout control の規則 3)。
                let il = floor_div(ln.wrapping_sub(32i64.wrapping_mul(dy)), 64i64.wrapping_mul(dy));
                if rn <= 64i64.wrapping_mul(il).wrapping_add(96).wrapping_mul(dy) {
                    lit.insert((il, j));
                }
                continue;
            }
            for i in i0..=i1 {
                lit.insert((i, j));
            }
        }
    }
    // 垂直のドロップアウト: 列の中心 x = 64 i + 32 を結ぶ中心間の垂直線分が両方の遷移の輪郭に
    // 交差し (平行四辺形との 2 つの交点が同じ線分に入り)、両端の画素が灯っていなければ下の画素を灯す。
    let scan = lit.clone();
    for &(a0, b0, a1, b1, c0, c1) in &paras {
        let imin = floor_div(a0.min(a1).wrapping_sub(32), 64).wrapping_sub(1);
        let imax = floor_div(c0.max(c1).wrapping_sub(32), 64).wrapping_add(1);
        // 輪郭の 4 辺: (a0,b0)->(a1,b1) 左、(a1,b1)->(c1,b1) 上、(c1,b1)->(c0,b0) 右、(c0,b0)->(a0,b0) 底
        let edges = [(a0, b0, a1, b1), (a1, b1, c1, b1), (c1, b1, c0, b0), (c0, b0, a0, b0)];
        for i in imin..=imax {
            let x = 64i64.wrapping_mul(i).wrapping_add(32);
            // 各辺との交点の y (分子, 分母。分母は正に揃える)
            let mut crossings: Vec<(i128, i128)> = Vec::new();
            for &(ex1, ey1, ex2, ey2) in &edges {
                let (lo_x, hi_x) = if ex1 < ex2 { (ex1, ex2) } else { (ex2, ex1) };
                if ex1 == ex2 || x < lo_x || x > hi_x {
                    continue;
                }
                // y = ey1 + (x - ex1) (ey2 - ey1) / (ex2 - ex1) を分子/分母で
                let mut num = i128::from(ey1).wrapping_mul(i128::from(ex2.wrapping_sub(ex1))).wrapping_add(i128::from(x.wrapping_sub(ex1)).wrapping_mul(i128::from(ey2.wrapping_sub(ey1))));
                let mut den = i128::from(ex2.wrapping_sub(ex1));
                if den < 0 {
                    num = num.wrapping_neg();
                    den = den.wrapping_neg();
                }
                if den != 0 {
                    crossings.push((num, den));
                }
            }
            if crossings.len() < 2 {
                continue;
            }
            // 最小と最大の交点
            let Some(&first) = crossings.first() else { continue };
            let (mut lo, mut hi) = (first, first);
            for &c in crossings.iter().skip(1) {
                if c.0.wrapping_mul(lo.1) < lo.0.wrapping_mul(c.1) {
                    lo = c;
                }
                if c.0.wrapping_mul(hi.1) > hi.0.wrapping_mul(c.1) {
                    hi = c;
                }
            }
            // lo の入る線分: 64 jj + 32 <= lo < 64 jj + 96 なる jj
            // jj = floor((lo - 32) / 64)
            let jj_num = lo.0.wrapping_sub(32i128.wrapping_mul(lo.1));
            let jj_den = 64i128.wrapping_mul(lo.1);
            let jj128 = floor_div(jj_num, jj_den);
            if jj128 < i128::from(i64::MIN) || jj128 > i128::from(i64::MAX) {
                continue;
            }
            let Ok(jj) = i64::try_from(jj128) else { continue };
            // hi <= 64 jj + 96 か (両方の交点が同じ線分に入るか)
            let rhs = i128::from(64i64.wrapping_mul(jj).wrapping_add(96));
            if hi.0 > rhs.wrapping_mul(hi.1) {
                continue;
            }
            // 両端の画素が走査線で灯っていなければ下を灯す
            if !scan.contains(&(i, jj)) && !scan.contains(&(i, jj.wrapping_add(1))) {
                lit.insert((i, jj));
            }
        }
    }
    Some(lit)
}

/// グリフの画素とその値 (mono なら 1): 太字の合成は各画素に左の隣の値を足す (ただし 1 まで)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 灯る画素と値の写し @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn pixels_mono(z: &Scale, rs: &[(i64, i64, i64, i64)]) -> Option<sake_ordered::BTreeMap<(i64, i64), i64>> {
    let mut v = sake_ordered::BTreeMap::new();
    for (i, j) in samples(z, rs, 1)? {
        v.insert((i, j), 1i64);
    }
    if !z.asked.bold {
        return Some(v);
    }
    let mut b = sake_ordered::BTreeMap::new();
    for (&(i, j), &n) in &v {
        for p in [(i, j), (i.wrapping_add(1), j)] {
            let e = b.entry(p).or_insert(0i64);
            *e = e.wrapping_add(n).min(1);
        }
    }
    Some(b)
}

#[cfg(test)]
mod tests;
