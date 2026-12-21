//! TrueType のフォントの計測とグリフの描画: 選んだフォントがメモリのフォント (AddFontMemResourceEx) のときの
//! GetTextMetricsA・GetCharWidth32A・GetCharABCWidthsA・GetTextExtentPoint32A・GetTextExtentExPointA・GetGlyphOutlineA。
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
use crate::win::division::{ceil_div, floor_div};
use crate::win::gdi32::text::font::Font;
use crate::win::gdi32::text::ttf::{self, Ttf};

/// n / d を半分上に丸める (d > 0)。
///
/// # 契約
/// - 前: d は正
/// - 後: n / d の半分上の丸め
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64) -> i64)]
fn rnd(n: i64, d: i64) -> i64 {
    floor_div(n.checked_mul(2).unwrap_or(i64::MAX).checked_add(d).unwrap_or(i64::MAX), d.checked_mul(2).unwrap_or(1))
}


/// フォントと要求から決まる大きさの情報。
#[derive(Clone, Copy, Debug)]
pub struct Sized {
    /// 大きさの比 (分子・分母。負の lfHeight なら em、正ならセル)。
    num: i64,
    den: i64,
    /// 丸めた ppem (アウトラインの升目の 1 ピクセルあたり)。
    ppem: i64,
    /// フォントの upm。
    upm: i64,
    /// 上がり (フォントの単位)。
    ascent: i64,
    /// 下がり (符号付き。フォントの単位)。
    descent: i64,
    /// 太字の合成なら真。
    bold: bool,
    /// 斜体の合成なら真。
    italic: bool,
}

impl Sized {
    /// フォントの単位の値をピクセルに (半分上に丸める)。
    ///
    /// # 契約
    /// - 後: ピクセルの値
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i64) -> i64)]
    fn px(&self, v: i64) -> i64 {
        rnd(v.checked_mul(self.num).unwrap_or(i64::MAX), self.den)
    }

    /// フォントの単位の値を丸めた ppem の 1/64 ピクセルに。
    ///
    /// # 契約
    /// - 後: 1/64 ピクセルの値
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i64) -> i64)]
    fn q(&self, v: i64) -> i64 {
        rnd(v.checked_mul(self.ppem).unwrap_or(i64::MAX).checked_mul(64).unwrap_or(i64::MAX), self.upm)
    }

    /// グリフの点を 1/64 ピクセルに (斜体ならずらす)。
    ///
    /// # 契約
    /// - 後: 1/64 ピクセルの点
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i64, i64) -> (i64, i64))]
    fn point(&self, x: i64, y: i64) -> (i64, i64) {
        let (qx, qy) = (self.q(x), self.q(y));
        if self.italic {
            (qx.checked_add(shear(qy)).unwrap_or(i64::MAX), qy)
        } else {
            (qx, qy)
        }
    }
}

/// 斜体の合成のずらし: 1/64 ピクセルの y (上向き) に 0x5700 / 2^16 を掛けて、半分を遠くに丸める。
///
/// # 契約
/// - 後: ずらしの量 (1/64 ピクセル)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64) -> i64)]
fn shear(y: i64) -> i64 {
    let p = y.checked_mul(0x5700).unwrap_or(i64::MAX);
    p.saturating_add(0x8000).saturating_sub(i64::from(p < 0)) >> 16
}

/// フォントと要求 (論理フォントの高さ・太さ・斜体) から大きさの情報を作る。
///
/// # 契約
/// - 拒む: upm かセルが正でなければ `None`
/// - 後: 大きさの情報 @test(sake::guests gdifont::the_default_host_matches_windows)
pub fn sized(font: &Ttf, logical: &Font) -> Option<Sized> {
    let hhea = font.hhea?;
    let upm = i64::from(font.upm);
    // 上がりと下がりとセル: OS/2 なら usWinAscent・usWinDescent、無ければ head の yMax・-yMin と hhea の差。
    let (ascent, descent, cell) = match font.os2 {
        Some(os2) => {
            let a = i64::from(os2.win_ascent);
            let d = i64::from(os2.win_descent);
            (a, d, a.checked_add(d)?)
        }
        None => (i64::from(font.head_box.3), i64::from(font.head_box.1).checked_neg()?, i64::from(hhea.0).checked_sub(i64::from(hhea.1))?),
    };
    if upm <= 0 || cell <= 0 {
        return None;
    }
    let h = i64::from(logical.effective_height());
    let (num, den) = if h < 0 { (h.checked_neg()?, upm) } else { (h, cell) };
    Some(Sized { num, den, ppem: rnd(num.checked_mul(upm)?, den), upm, ascent, descent, bold: logical.is_bold(), italic: logical.is_italic() })
}

/// TEXTMETRIC のフォントによる欄 (高さ・上がり・下がり・内外の行間・平均と最大の幅・太さ・斜体の順)。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 測った規則の各欄 @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&Ttf, &Font) -> Option<[i64; 9]>)]
pub fn metrics(font: &Ttf, logical: &Font) -> Option<[i64; 9]> {
    let z = sized(font, logical)?;
    let hhea = font.hhea?;
    let ascent = z.px(z.ascent);
    let descent = z.px(z.descent).max(0);
    let height = ascent.checked_add(descent)?;
    let line_gap = i64::from(hhea.2);
    let external = match font.os2 {
        Some(_) => {
            let cell_gap = z.ascent.checked_add(z.descent)?.checked_sub(i64::from(hhea.0).checked_sub(i64::from(hhea.1))?)?;
            z.px((line_gap.checked_sub(cell_gap)?).max(0))
        }
        None => z.px(line_gap.max(0)),
    };
    let box_width = i64::from(font.head_box.2).checked_sub(i64::from(font.head_box.0))?;
    let bold = i64::from(z.bold);
    // 平均の幅: OS/2 の xAvgCharWidth。0 ならフォントの矩形の半分。OS/2 が無ければ 3 分の 2。
    let ave = match font.os2 {
        Some(os2) if os2.avg != 0 => z.px(i64::from(os2.avg)),
        Some(_) => rnd(box_width.checked_mul(z.num)?, z.den.checked_mul(2)?),
        None => rnd(box_width.checked_mul(2)?.checked_mul(z.num)?, z.den.checked_mul(3)?),
    }
    .checked_add(bold)?;
    let max = z.px(box_width).checked_add(bold)?;
    let italic = if z.italic { 255 } else { 0 };
    Some([height, ascent, descent, height.checked_sub(z.ppem)?, external, ave, max, i64::from(logical.weight()), italic])
}

/// 符号位置の文字の幅 (GetCharWidth32A): advance を大きさで割って半分上に丸め、太字なら 1 を足す。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字の幅 @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ttf, &Font, u32) -> Option<i64>)]
pub fn width(font: &Ttf, logical: &Font, cp: u32) -> Option<i64> {
    let z = sized(font, logical)?;
    let glyph = usize::from(ttf::glyph_of(font, cp));
    let advance = i64::from(font.advances.get(glyph).copied().unwrap_or(0));
    let w = z.px(advance);
    if advance > 0 && z.bold {
        w.checked_add(1)
    } else {
        Some(w)
    }
}

/// GetCharABCWidthsA の 1 文字の答え。
///
/// # 契約
/// - 拒む: 大きさが決まらないかアウトラインの無いグリフなら `None`
/// - 後: (a, b, c)。アウトラインが上がりと下がりの外なら空の矩形 (a 0・b 1・c w-1) @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ttf, &Font, u32) -> Option<(i64, i64, i64)>)]
pub fn abc(font: &Ttf, logical: &Font, cp: u32) -> Option<(i64, i64, i64)> {
    let z = sized(font, logical)?;
    let w = width(font, logical, cp)?;
    let glyph = usize::from(ttf::glyph_of(font, cp));
    let (bbox, contours) = font.glyphs.get(glyph)?.as_ref()?;
    let (x0, y0, x1, y1) = (i64::from(bbox.0), i64::from(bbox.1), i64::from(bbox.2), i64::from(bbox.3));
    if y1 < z.descent.wrapping_neg() || y0 > z.ascent {
        return Some((0, 1, w.checked_sub(1)?));
    }
    // 境界を 1/64 ピクセルに: 左は半分下に、右は半分上に。斜体ならずらした点の範囲。
    let (l, r) = if z.italic {
        let mut lo = i64::MAX;
        let mut hi = i64::MIN;
        for contour in contours {
            for &(px, py) in contour {
                let (qx, _) = z.point(i64::from(px), i64::from(py));
                lo = lo.min(qx);
                hi = hi.max(qx);
            }
        }
        if lo == i64::MAX {
            return None;
        }
        (lo, hi)
    } else {
        (z.q(x0), z.q(x1))
    };
    let a = ceil_div(l.checked_sub(32)?, 64);
    let right = floor_div(r.checked_add(32)?, 64);
    let bold = i64::from(z.bold);
    let b = right.checked_sub(a)?.max(1).checked_add(bold)?;
    Some((a, b, w.checked_sub(a)?.checked_sub(b)?))
}

/// グリフの矩形の列 (このフォントのグリフは全て矩形): 輪郭が角を時計回りに回る矩形なら (x0, y0, x1, y1)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 矩形でない輪郭があれば `None`、グリフが無ければ空 @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Ttf, u16) -> Option<Vec<(i64, i64, i64, i64)>>)]
fn rects(font: &Ttf, glyph: u16) -> Option<Vec<(i64, i64, i64, i64)>> {
    let index = usize::from(glyph);
    let slot = font.glyphs.get(index)?;
    let Some((_, contours)) = slot else {
        return Some(Vec::new());
    };
    let mut out = Vec::new();
    for c in contours {
        match c.as_slice() {
            [(x0, y0), (xa, y1), (x1, yb), (xc, yc)] if *xa == *x0 && *yb == *y1 && *xc == *x1 && *yc == *y0 && x0 < x1 && y0 < y1 => {
                out.push((i64::from(*x0), i64::from(*y0), i64::from(*x1), i64::from(*y1)));
            }
            _ => return None,
        }
    }
    Some(out)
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
#[flux_rs::spec(fn(&Sized, &[(i64, i64, i64, i64)], i64) -> Option<std::collections::BTreeSet<(i64, i64)>>)]
fn samples(z: &Sized, rs: &[(i64, i64, i64, i64)], k: i64) -> Option<std::collections::BTreeSet<(i64, i64)>> {
    if z.italic {
        return slanted(z, rs, k);
    }
    let q = |v: i64| z.q(v).wrapping_mul(k);
    let rs: Vec<(i64, i64, i64, i64)> = rs.iter().map(|&(a, b, c, d)| (q(a), q(b), q(c), q(d))).collect();
    let mut lit = std::collections::BTreeSet::new();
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
#[flux_rs::spec(fn(&Sized, &[(i64, i64, i64, i64)], i64) -> Option<std::collections::BTreeSet<(i64, i64)>>)]
fn slanted(z: &Sized, rs: &[(i64, i64, i64, i64)], k: i64) -> Option<std::collections::BTreeSet<(i64, i64)>> {
    let mut lit = std::collections::BTreeSet::new();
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
#[flux_rs::spec(fn(&Sized, &[(i64, i64, i64, i64)]) -> Option<std::collections::BTreeMap<(i64, i64), i64>>)]
fn pixels_mono(z: &Sized, rs: &[(i64, i64, i64, i64)]) -> Option<std::collections::BTreeMap<(i64, i64), i64>> {
    let mut v = std::collections::BTreeMap::new();
    for (i, j) in samples(z, rs, 1)? {
        v.insert((i, j), 1i64);
    }
    if !z.bold {
        return Some(v);
    }
    let mut b = std::collections::BTreeMap::new();
    for (&(i, j), &n) in &v {
        for p in [(i, j), (i.wrapping_add(1), j)] {
            let e = b.entry(p).or_insert(0i64);
            *e = e.wrapping_add(n).min(1);
        }
    }
    Some(b)
}

/// グリフの黒い箱と TextOut の描く行の範囲: ベースラインの下の下がり (符号付き) から上がりまで。
///
/// # 契約
/// - 拒む: なし
/// - 後: (下行の限界、上行の限界) @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Sized) -> (i64, i64))]
pub fn clip_rows(z: &Sized) -> (i64, i64) {
    (z.px(z.descent).wrapping_neg(), z.px(z.ascent))
}


/// 1 文字のグリフが灯す画素 (升目の座標。ベースラインから上向きの y): 大きさの計算を使い回す版。
///
/// # 契約
/// - 前: `z` はこのフォントと論理フォントの `sized` @type(Ttf, Font)
/// - 拒む: なし
/// - 後: 灯す画素の集合 (走査変換できなければ `None`) @test(sake::guests gdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Ttf, &Font, &Sized, u32) -> Option<Vec<(i64, i64)>>)]
pub fn glyph_pixels(font: &Ttf, logical: &Font, z: &Sized, cp: u32) -> Option<Vec<(i64, i64)>> {
    let _ = logical;
    let rs = rects(font, ttf::glyph_of(font, cp))?;
    Some(pixels_mono(z, &rs)?.into_keys().collect())
}


/// 埋め込みのビットマップの打ち込みが使えれば 1 文字のグリフが灯す画素 (升目の座標。ベースラインから上向きの y)。
/// 使えるのは大きさが打ち込みの ppem にちょうど合い (割り切れる)・斜体でないとき。太字は左の隣を足す合成。
///
/// 篩型で絞らない: 符号位置はゲストの読む任意のバイト列に依る
///
/// # 契約
/// - 拒む: 打ち込みが無い、大きさが合わない、斜体、グリフのビットマップが無ければ `None`
/// - 後: 画素の列 (ペンの右 i・ベースラインの上 j) @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
#[flux_rs::sig(fn(&Ttf, &Font, &Sized, u32) -> Option<Vec<(i64, i64)>>)]
pub fn bitmap_pixels(font: &Ttf, logical: &Font, z: &Sized, cp: u32) -> Option<Vec<(i64, i64)>> {
    let _ = logical;
    if z.italic {
        return None;
    }
    // 割り切れる大きさだけ: num * upm / den が整数の ppem。
    let scaled = z.num.checked_mul(z.upm)?;
    let quot = scaled.checked_div(z.den)?;
    if quot.checked_mul(z.den)? != scaled {
        return None;
    }
    let ppem = u8::try_from(quot).ok()?;
    let bitmaps = font.bitmaps.as_ref()?;
    let glyph = bitmaps.glyph(ppem, ttf::glyph_of(font, cp))?;
    let mut out = glyph.pixel_coords()?;
    if z.bold {
        let thick: Vec<(i64, i64)> = out.iter().map(|&(i, j)| (i.wrapping_add(1), j)).collect();
        out.extend(thick);
    }
    Some(out)
}


/// GetGlyphOutlineA (GGO_BITMAP) の答え。
pub struct Outline {
    /// ビットマップのバイト数 (必要な大きさ)。
    pub need: usize,
    /// 黒い箱の幅。
    pub bx: i64,
    /// 黒い箱の高さ。
    pub by: i64,
    /// 原点の x。
    pub ox: i64,
    /// 原点の y。
    pub oy: i64,
    /// 文字の進み。
    pub inc: i64,
    /// ビットマップ (上から下の行で DWORD に揃える)。
    pub bits: Vec<u8>,
}

/// DWORD に揃えたビットマップの行にビットを立てる (MSB 先)。
///
/// 篩型で絞らない: 行とビットの位置は字形の任意の値 (範囲の外は置かない)
///
/// # 契約
/// - 前: `stride` は行のバイト数
/// - 拒む: なし
/// - 後: 範囲に収まればビットを立てる
/// - 変える: bytes
#[flux_rs::sig(fn(&mut [u8], i64, i64, i64))]
fn set_packed_bit(bytes: &mut [u8], stride: i64, row: i64, bit: i64) {
    let (Ok(at), Ok(byte), Ok(shift)) = (usize::try_from(row.wrapping_mul(stride)), usize::try_from(bit.wrapping_div(8)), u32::try_from(bit.wrapping_rem(8))) else {
        return;
    };
    let slot = at.wrapping_add(byte);
    if let Some(b) = bytes.get_mut(slot) {
        *b |= 0x80u8.wrapping_shr(shift);
    }
}

/// 打ち込みのグリフの x 列 y 行が灯っているか (太字なら左の隣のにじみも灯る)。
///
/// 篩型で絞らない: 行と列はどの値もありうる (範囲の外は偽)
///
/// # 契約
/// - 拒む: なし
/// - 後: 灯っていれば真
#[flux_rs::sig(fn(&super::ebdt::BitmapGlyph, bool, i64, i64) -> bool)]
fn strike_lit(glyph: &super::ebdt::BitmapGlyph, bold: bool, x: i64, y: i64) -> bool {
    let (Ok(x), Ok(y)) = (u8::try_from(x), u8::try_from(y)) else {
        return false;
    };
    if x >= glyph.width || y >= glyph.height {
        return false;
    }
    if glyph.bit(x, y) {
        return true;
    }
    bold && x >= 1 && glyph.bit(x - 1, y)
}

/// 埋め込みのビットマップの打ち込みでの GetGlyphOutlineA の答え。
/// 黒い箱は灯った画素の外接の矩形 (全部消えていれば打ち込みの寸法のまま)、原点は
/// (bearing_x + 左の列、bearing_y - 上の行)。ビットマップは切り詰めた範囲。
///
/// 篩型で絞らない: 符号位置はゲストの読む任意のバイト列に依る
///
/// # 契約
/// - 拒む: 打ち込みが無い、大きさが合わない、斜体、グリフのビットマップが無ければ `None`
/// - 後: 測った規則の答え @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
#[flux_rs::sig(fn(&Ttf, &Font, &Sized, u32) -> Option<Outline>)]
fn glyph_outline_strike(font: &Ttf, logical: &Font, z: &Sized, cp: u32) -> Option<Outline> {
    if z.italic {
        return None;
    }
    let product = z.num.checked_mul(z.upm)?;
    let quot = product.checked_div(z.den)?;
    if quot.checked_mul(z.den)? != product {
        return None;
    }
    let ppem = u8::try_from(quot).ok()?;
    let bitmaps = font.bitmaps.as_ref()?;
    let glyph = bitmaps.glyph(ppem, ttf::glyph_of(font, cp))?;
    let inc = width(font, logical, cp)?;
    // 灯った画素の範囲 (太字なら右に 1 画素のにじみ)。
    let mut c0 = i64::MAX;
    let mut c1 = i64::MIN;
    let mut r0 = i64::MAX;
    let mut r1 = i64::MIN;
    for y in 0..i64::from(glyph.height) {
        for x in 0..=i64::from(glyph.width) {
            if x < i64::from(glyph.width) && strike_lit(&glyph, z.bold, x, y) {
                c0 = c0.min(x);
                c1 = c1.max(x);
                r0 = r0.min(y);
                r1 = r1.max(y);
            }
        }
    }
    let (c0, c1, r0, r1) = if c0 > c1 {
        // 全部消えている: 打ち込みの寸法のまま。
        (0i64, i64::from(glyph.width) - 1, 0i64, i64::from(glyph.height) - 1)
    } else {
        (c0, c1, r0, r1)
    };
    let w = c1.wrapping_sub(c0).wrapping_add(1);
    let rows = r1.wrapping_sub(r0).wrapping_add(1);
    let stride = w.wrapping_add(31).wrapping_div(32).wrapping_mul(4);
    let mut bytes = vec![0u8; usize::try_from(stride.wrapping_mul(rows)).ok()?];
    for y in r0..=r1 {
        for x in c0..=c1 {
            if strike_lit(&glyph, z.bold, x, y) {
                set_packed_bit(&mut bytes, stride, y.wrapping_sub(r0), x.wrapping_sub(c0));
            }
        }
    }
    let ox = i64::from(glyph.bearing_x).wrapping_add(c0);
    let oy = i64::from(glyph.bearing_y).wrapping_sub(r0);
    Some(Outline { need: bytes.len(), bx: w, by: rows, ox, oy, inc, bits: bytes })
}

/// GetGlyphOutlineA (GGO_BITMAP) の答え: (ビットマップの大きさ、黒い箱の幅と高さ、原点、進み、ビットマップ)。
/// ビットマップは上から下の行で、行は DWORD に揃える。黒い箱は行が上がりと下がりの範囲に収まる部分。
///
/// # 契約
/// - 拒む: 大きさの決まらないフォント、走査変換できないグリフ、行が全部範囲の外、ビットマップの大きさがあふれるなら `None`
/// - 後: 測った規則の答え @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ttf, &Font, u32) -> Option<Outline>)]
pub fn glyph_outline(font: &Ttf, logical: &Font, cp: u32) -> Option<Outline> {
    let z = sized(font, logical)?;
    if let Some(outline) = glyph_outline_strike(font, logical, &z, cp) {
        return Some(outline);
    }
    let rs = rects(font, ttf::glyph_of(font, cp))?;
    let inc = width(font, logical, cp)?;
    let v = pixels_mono(&z, &rs)?;
    let Some(&(x, y)) = v.keys().next() else {
        // 空のグリフ: 黒い箱 1x1、ビットマップ無し。
        return Some(Outline { need: 0, bx: 1, by: 1, ox: 0, oy: 0, inc, bits: Vec::new() });
    };
    // ビットマップには全画素を含め、黒い箱の高さと原点には行の範囲内だけを使う。
    let (lo, hi) = clip_rows(&z);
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
        set_packed_bit(&mut bytes, stride, y1.wrapping_sub(j), i.wrapping_sub(x0));
    }
    let black_h = r1.checked_sub(r0)?.checked_add(1)?;
    Some(Outline { need: bytes.len(), bx: w, by: black_h, ox: x0, oy: r1.wrapping_add(1), inc, bits: bytes })
}
