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

/// 区間を左から並べ、空を落とし、重なるか接するものを繋げる。
fn normalized(mut spans: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    spans.sort_unstable();
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(spans.len());
    for (left, right) in spans {
        if right <= left {
            continue;
        }
        match out.last_mut() {
            Some(last) if left <= last.1 => last.1 = last.1.max(right),
            _ => out.push((left, right)),
        }
    }
    out
}
