//! GDI の図形の純粋な計算: 曲線の平坦化、走査、領域。点はどれも (x, y)。

pub mod arc;
pub mod bezier;
pub mod figure;
pub mod colormap;
pub mod gradient;
pub mod halftone;
pub mod iconfit;
pub mod map;
pub mod path;
pub mod plane;
pub mod polygon;
pub mod region;
pub mod round;
pub mod scan;
pub mod boxglyph;
pub mod styled;
pub mod wide;

/// 行の番号と、その行の左から並ぶ `[左, 右)` の区間。行は上から下へ並び、区間の無い行は入れない。
pub type Rows = Vec<(i64, Vec<(i64, i64)>)>;

