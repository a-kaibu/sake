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

use super::font::Font;
use super::ttf::{self, Ttf};

/// n / d を半分上に丸める (d > 0)。
///
/// # 契約
/// - 前: d は正
/// - 後: n / d の半分上の丸め
fn rnd(n: i64, d: i64) -> i64 {
    (n.checked_mul(2).unwrap_or(i64::MAX)).checked_add(d).unwrap_or(i64::MAX).div_euclid(d.checked_mul(2).unwrap_or(1))
}

/// n / d を切り上げる (d > 0)。
///
/// # 契約
/// - 前: d は正
/// - 後: n / d の切り上げ
fn ceil(n: i64, d: i64) -> i64 {
    n.checked_neg().unwrap_or(i64::MIN).div_euclid(d).checked_neg().unwrap_or(i64::MAX)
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
    /// - 前: なし
    /// - 後: ピクセルの値
    fn px(&self, v: i64) -> i64 {
        rnd(v.checked_mul(self.num).unwrap_or(i64::MAX), self.den)
    }

    /// フォントの単位の値を丸めた ppem の 1/64 ピクセルに。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 1/64 ピクセルの値
    fn q(&self, v: i64) -> i64 {
        rnd(v.checked_mul(self.ppem).unwrap_or(i64::MAX).checked_mul(64).unwrap_or(i64::MAX), self.upm)
    }

    /// グリフの点を 1/64 ピクセルに (斜体ならずらす)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 1/64 ピクセルの点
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
/// - 前: なし
/// - 後: ずらしの量 (1/64 ピクセル)
fn shear(y: i64) -> i64 {
    let p = y.checked_mul(0x5700).unwrap_or(i64::MAX);
    p.saturating_add(0x8000).saturating_sub(i64::from(p < 0)) >> 16
}

/// フォントと要求 (論理フォントの高さ・太さ・斜体) から大きさの情報を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: upm かセルが正でなければ `None`
/// - 後: 大きさの情報 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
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
    let height = i32::from_le_bytes(logical.header.first().copied().unwrap_or(0).to_le_bytes());
    let h = if height == 0 { -16i64 } else { i64::from(height) };
    let (num, den) = if h < 0 { (h.checked_neg()?, upm) } else { (h, cell) };
    let weight = logical.header.get(4).copied().unwrap_or(400);
    let marks = logical.header.get(5).copied().unwrap_or(0);
    let italic = marks & 0xFF != 0;
    Some(Sized { num, den, ppem: rnd(num.checked_mul(upm)?, den), upm, ascent, descent, bold: weight >= 700, italic })
}

/// TEXTMETRIC のフォントによる欄 (高さ・上がり・下がり・内外の行間・平均と最大の幅・太さ・斜体の順)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 測った規則の各欄 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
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
    let bold = if z.bold { 1 } else { 0 };
    // 平均の幅: OS/2 の xAvgCharWidth。0 ならフォントの矩形の半分。OS/2 が無ければ 3 分の 2。
    let ave = match font.os2 {
        Some(os2) if os2.avg != 0 => z.px(i64::from(os2.avg)),
        Some(_) => rnd(box_width.checked_mul(z.num)?, z.den.checked_mul(2)?),
        None => rnd(box_width.checked_mul(2)?.checked_mul(z.num)?, z.den.checked_mul(3)?),
    }
    .checked_add(bold)?;
    let max = z.px(box_width).checked_add(bold)?;
    let italic = if z.italic { 255 } else { 0 };
    let weight = logical.header.get(4).copied().unwrap_or(400);
    Some([height, ascent, descent, height.checked_sub(z.ppem)?, external, ave, max, i64::from(weight), italic])
}

/// 符号位置の文字の幅 (GetCharWidth32A): advance を大きさで割って半分上に丸め、太字なら 1 を足す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字の幅 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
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
/// - 前: なし
/// - 拒む: 大きさが決まらないかアウトラインの無いグリフなら `None`
/// - 後: (a, b, c)。アウトラインが上がりと下がりの外なら空の矩形 (a 0・b 1・c w-1) @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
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
    let a = ceil(l.checked_sub(32)?, 64);
    let right = r.checked_add(32)?.div_euclid(64);
    let bold = if z.bold { 1 } else { 0 };
    let b = right.checked_sub(a)?.max(1).checked_add(bold)?;
    Some((a, b, w.checked_sub(a)?.checked_sub(b)?))
}
