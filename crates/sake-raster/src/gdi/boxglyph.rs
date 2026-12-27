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

mod pixels;

use self::pixels::pixels_mono;

mod scale;

pub use self::scale::{Scale};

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

#[cfg(test)]
mod tests;
