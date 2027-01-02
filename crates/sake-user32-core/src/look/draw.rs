//! 見た目の描く命令。

use sake_gdi32_core::look::Smoothing;
use sake_geom::Point;
use sake_raster::gdi::region::Area;

use super::Ink;

/// 描くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Draw<B> {
    /// 矩形を色で塗る。
    Fill(Area, Ink),
    /// 矩形をブラシで塗る。
    Brush(Area, B),
    /// フォーカスの点線の矩形。
    Dots(Area, Ink),
    /// 左上の点からビットマップの全体を写す。
    Bitmap(Point<i64>, B),
    /// 左上の点と、文字のバイトと、色と、画素の決め方。
    Text(Point<i64>, Vec<u8>, Ink, Smoothing),
    /// これより後の全てを、矩形の中だけに描く。
    Within(Area),
}
