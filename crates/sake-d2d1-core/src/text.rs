//! 文字の並び (DrawGlyphRun) の置き場所と、埋め込みビットマップで描くかの判定。
//!
//! 全て Windows 実機 (guest/d2dtext.golden、MS Gothic) で測った。
//! - 描く先の画素の大きさ (ppem) は、em に変換と一インチの点の数の倍率を掛けて、半分は上へ丸める。
//! - その大きさの gasp の行が滑らかにする印を持たず、埋め込みビットマップがあれば、ビットマップの点をそのまま塗る。
//! - 字の置き場所は、送り幅を丸めずに足してから、字ごとに画素へ丸める (半分は大きい方)。
//! - 右から左の並びは、送り幅を引いてから字を置き、横のずらしも向きが逆になる。縦のずらしは上が正。

use sake_num::Clamped as _;
use sake_geom::{Point, Size};
use sake_vector::real::Real;

use crate::{Refused, Unmeasured};

#[cfg(test)]
mod tests;

/// gasp の、灰色で滑らかにする印 (GASP_DOGRAY) と、縦も滑らかにする印 (GASP_SYMMETRIC_SMOOTHING)。
const SMOOTHED: u16 = 0x0002 | 0x0008;

/// 画素の格子に揃う置き方: DIP に `scale` を掛けて `shift` を足すと画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    /// 一つの DIP の画素の数。
    pub scale: Real,
    /// DIP の原点の画素。
    pub shift: [Real; 2],
}

impl Grid {
    /// DIP から画素への行列 `matrix` の置き方。
    ///
    /// # 契約
    /// - 拒む: 回し・傾け・裏返し・縦横で違う倍率の行列と、有限でない行列は、測っていないので [`Unmeasured::Text`]
    /// - 後: 同じ置き方 @test(sake-d2d1-core text::tests)
    pub fn of([xx, xy, yx, yy, x, y]: [Real; 6]) -> Result<Grid, Refused> {
        let upright = xy.is_zero() && yx.is_zero() && Real::ZERO.below(xx) && xx.equals(yy);
        if upright && [xx, x, y].iter().all(|value| value.is_finite()) { Ok(Grid { scale: xx, shift: [x, y] }) } else { Err(Refused::Unmeasured(Unmeasured::Text)) }
    }

    /// DIP の点 `point` の、輪郭で描く字の原点: 画素と、その右へ 1/6 画素の数・下へ 1/5 画素の数。
    ///
    /// guest/d2dtextbig.golden の小数の位置の描画で測った。
    ///
    /// # 契約
    /// - 後: 画素の座標を 6 倍・5 倍して 0.5 を足して切り下げ、6・5 で割った商と余り @test(sake-d2d1-core text::tests)
    #[must_use]
    pub fn sample(&self, at: [Real; 2]) -> ([i32; 2], [u8; 2]) {
        self.sampled(at, Size { width: 6, height: 5 })
    }

    /// [`Grid::sample`] の、画素を横と縦の `parts` 個に分ける版。
    ///
    /// # 契約
    /// - 前: `parts` は 1 以上 127 以下
    /// - 後: 画素の座標を `parts` 倍して 0.5 を足して切り下げ、`parts` で割った商と余り @test(sake-d2d1-core text::tests)
    #[must_use]
    pub fn sampled(&self, [x, y]: [Real; 2], parts: Size<i32>) -> ([i32; 2], [u8; 2]) {
        let [across, down] = self.shift;
        let split = |at: Real, parts: i32| {
            let count = (at * Real::from_int(parts) + Real::HALF).floored();
            let [part, ..] = count.rem_euclid(parts).to_le_bytes();
            (count.div_euclid(parts), part)
        };
        let ((column, right), (row, lower)) = (split(x * self.scale + across, parts.width), split(y * self.scale + down, parts.height));
        ([column, row], [right, lower])
    }

    /// DIP の大きさ `em` の字の、画素の大きさ。
    ///
    /// # 契約
    /// - 後: `em` に倍率を掛けて半分は上へ丸めた数。負と数でない大きさは 0 @test(sake-d2d1-core text::tests)
    #[must_use]
    pub fn ppem(&self, em: Real) -> u32 {
        (em * self.scale + Real::HALF).floored().max(0).cast_unsigned()
    }

    /// DIP の点 `point` に一番近い画素の角 (ちょうど半分は大きい方)。
    ///
    /// # 契約
    /// - 後: 画素の座標に 0.5 を足して切り下げた数 @test(sake-d2d1-core text::tests)
    #[must_use]
    pub fn pixel(&self, [x, y]: [Real; 2]) -> [i32; 2] {
        let [across, down] = self.shift;
        [(x * self.scale + across + Real::HALF).floored(), (y * self.scale + down + Real::HALF).floored()]
    }
}

/// 大きさの gasp の印が `behavior` で、埋め込みビットマップがある (`strike`) 字は、ビットマップで描くか。
///
/// # 契約
/// - 後: ビットマップがあり、滑らかにする印が無いときだけ `true` @test(sake-d2d1-core text::tests)
#[must_use]
pub const fn bitmapped(behavior: Option<u16>, strike: bool) -> bool {
    matches!(behavior, Some(flags) if flags & SMOOTHED == 0) && strike
}

/// 字ごとの送り幅とずらし。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advanced {
    /// 次の字までの送り幅 (DIP)。
    pub advance: Real,
    /// 進む向きへのずらし。
    pub along: Real,
    /// 上へのずらし。
    pub up: Real,
}

/// 設計の単位の送り幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Designed {
    /// 送り幅。
    pub units: u16,
    /// 模した太字が送り幅に足す長さ (em の単位)。太字でなければ 0。
    pub wider: u16,
    /// em の単位の数。
    pub per_em: u16,
}

/// 設計の単位の送り幅の、大きさ `em` の字の送り幅 (DIP)。
///
/// # 契約
/// - 後: (`units` + `wider`) × `em` ÷ `per_em` @test(sake-d2d1-core text::tests)
#[must_use]
pub fn designed(Designed { units, wider, per_em }: Designed, em: Real) -> Real {
    Real::from_int(i32::from(units.saturating_add(wider))) * em / Real::from_int(i32::from(per_em))
}

/// 基線の原点 `origin` から並べた字の、それぞれの置き場所の画素。
///
/// # 契約
/// - 後: 左から右の字は、前の字の送り幅の和だけ右。右から左の字は、その字までの送り幅の和だけ左。ずらしを足してから画素に丸める @test(sake-d2d1-core text::tests)
#[must_use]
pub fn pens(grid: Grid, [x, y]: [Real; 2], right_to_left: bool, glyphs: &[Advanced]) -> Vec<[i32; 2]> {
    origins([x, y], right_to_left, glyphs).into_iter().map(|at| grid.pixel(at)).collect()
}

/// 基線の原点 `origin` から並べた字の、それぞれの原点 (DIP)。
///
/// # 契約
/// - 後: [`pens`] の丸める前の点 @test(sake-d2d1-core text::tests)
#[must_use]
pub fn origins([x, y]: [Real; 2], right_to_left: bool, glyphs: &[Advanced]) -> Vec<[Real; 2]> {
    let mut run = Real::ZERO;
    glyphs
        .iter()
        .map(|glyph| {
            let across = if right_to_left {
                run = run + glyph.advance;
                x - run - glyph.along
            } else {
                let across = x + run + glyph.along;
                run = run + glyph.advance;
                across
            };
            [across, y - glyph.up]
        })
        .collect()
}

/// 模した太字の字を平滑化せずに描くとき、点の長方形を右へ重ねる画素の数だけ広げる。em が `ppem` 画素の字は
/// `ppem` / 50 に最も近い数 (1 以上) だけ重ねる (CI の Windows の guest/d2dbold.golden で測った)。
///
/// # 契約
/// - 後: どの長方形も右の端だけが同じ数だけ右へ動く @test(sake_d2d1_core::text::tests::bold_dots_widen_to_the_right)
#[must_use]
pub fn emboldened(mut dots: Vec<[i32; 4]>, ppem: u32) -> Vec<[i32; 4]> {
    let wider = i32::clamped(ppem.saturating_add(25).wrapping_div(50).max(1));
    for [_, _, right, _] in &mut dots {
        *right = right.saturating_add(wider);
    }
    dots
}

/// 大きさ `size` の点の像の、横に続く点の長方形を、左上が `corner` の画素に置く。
///
/// # 契約
/// - 後: 長方形は重ならず、合わせるとちょうど `lit` の点。画素が 32 ビットに収まらない点は除く @test(sake-d2d1-core text::tests)
pub fn runs<F: Fn(u8, u8) -> bool>(Size { width, height }: Size<u8>, Point { x, y }: Point<i32>, lit: F) -> Vec<[i32; 4]> {
    let mut found = Vec::new();
    for row in 0..height {
        let mut start: Option<u8> = None;
        for column in 0..=width {
            let on = column < width && lit(column, row);
            match (start, on) {
                (None, true) => start = Some(column),
                (Some(from), false) => {
                    let edges = x.checked_add(i32::from(from)).zip(y.checked_add(i32::from(row))).zip(x.checked_add(i32::from(column)).zip(y.checked_add(i32::from(row)).and_then(|at| at.checked_add(1))));
                    found.extend(edges.map(|((left, top), (right, bottom))| [left, top, right, bottom]));
                    start = None;
                }
                (None, false) | (Some(_), true) => {}
            }
        }
    }
    found
}

/// NUL で終わる UTF-16 LE の道筋 `bytes` の、最後の `\` の後の名前。
///
/// # 契約
/// - 後: 最初の NUL より前の、最後の `\` より後の単位。端の 1 バイトは読まない @test(sake-d2d1-core text::tests)
#[must_use]
pub fn file_name(bytes: &[u8]) -> Vec<u16> {
    let mut name: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|&unit| unit != 0).collect();
    if let Some(at) = name.iter().rposition(|&unit| unit == u16::from(b'\\')) {
        name.drain(..=at);
    }
    name
}

/// 名前 `known` が、ASCII の大文字と小文字を区別せずに UTF-16 の `asked` と同じか。
///
/// # 契約
/// - 後: ASCII の字を小文字にした単位の並びが等しいときだけ `true` @test(sake-d2d1-core text::tests)
#[must_use]
pub fn same_name(known: &str, asked: &[u16]) -> bool {
    let lower = |unit: u16| match u8::try_from(unit) {
        Ok(byte) => u16::from(byte.to_ascii_lowercase()),
        Err(core::num::TryFromIntError { .. }) => unit,
    };
    known.encode_utf16().map(lower).eq(asked.iter().copied().map(lower))
}

/// 字の像の点 `dots` (像の左上からの画素と濃さ) を、左上が `corner` の画素に置く。
///
/// # 契約
/// - 後: 並びと濃さはそのまま、画素は `corner` だけ移る (64 ビットの端で止まる) @test(sake-d2d1-core text::tests)
#[must_use]
pub fn placed(Point { x: column, y: row }: Point<i32>, mut dots: Vec<((i64, i64), [u8; 3])>) -> Vec<((i64, i64), [u8; 3])> {
    for ((across, down), _) in &mut dots {
        *across = across.saturating_add(i64::from(column));
        *down = down.saturating_add(i64::from(row));
    }
    dots
}
