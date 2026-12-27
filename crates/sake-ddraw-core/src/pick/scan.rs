//! Pick が三角形を走査する規則 (d3dim.dll の計算の順のまま。実機: guest/d3d1pick.golden の row の行)。
//!
//! 頂点の行は 0 の向きへ切り捨てた整数で、行は上の頂点から下の頂点の手前まで。一行の列は左の辺の整数部から右の辺の整数部の手前まで。
//! 辺の列は 16.16、深度は 8.24 の固定小数で、単精度で出した傾きを切り捨てて足す。一行の深度は左の端の列から数える。

use sake_raster::single::{narrow, trunc_i32};
use sake_raster::soft3d::vertex::Vertex;

use super::At;

/// 16.16 と 8.24 の一。
const COLUMN: f32 = 65536.0;
const DEPTH: f32 = 16_777_216.0;
/// 32 ビットの整数に入らない大きさの始まり。
const BEYOND: f32 = 2_147_483_648.0;

/// 固定小数への変換。0 の向きへ切り捨て、32 ビットの端で止める。数でなければ負の端。
fn fixed(value: f32, one: f32) -> i32 {
    let scaled = value * one;
    if scaled.is_nan() { i32::MIN } else { trunc_i32(scaled) }
}

/// 頂点の行。32 ビットに収まらない値と数でない値は負の端。
fn row_of(y: f32) -> i32 {
    if y.abs() < BEYOND { trunc_i32(y) } else { i32::MIN }
}

/// 行の数を単精度にする。
fn single(rows: i32) -> f32 {
    sake_raster::single::nearest_f32(i64::from(rows))
}

/// 行ごとに決まった量を足す固定小数の値。
#[derive(Clone, Copy)]
struct Walk {
    /// 区間の最初の行の値。
    from: i32,
    /// 一行ごとに足す量。
    step: i32,
}

impl Walk {
    const fn after(self, rows: i32) -> i32 {
        self.from.wrapping_add(rows.wrapping_mul(self.step))
    }
}

/// 上の頂点から `rows` 行が同じ傾きの区間。
struct Band {
    rows: i32,
    left: Walk,
    right: Walk,
    depth: Walk,
}

/// 左か右の辺。`x` の列から、`run` 行で `across` 列動く。
fn edge(x: f32, across: f32, run: i32) -> Walk {
    Walk { from: fixed(x, COLUMN), step: fixed(across / single(run), COLUMN) }
}

/// 深度の辺。
fn slope(z: f32, rise: f32, run: i32) -> Walk {
    Walk { from: fixed(z, DEPTH), step: fixed(rise / single(run), DEPTH) }
}

/// 上の辺が平らな形。`a` と `b` が上の左と右、`c` が下。
fn pointed_down([a, b, c]: [&Vertex; 3], height: i32) -> Band {
    let [ax, _] = a.at;
    let [bx, _] = b.at;
    let [cx, _] = c.at;
    Band { rows: height, left: edge(ax, cx - ax, height), right: edge(bx, cx - bx, height), depth: slope(a.z, c.z - a.z, height) }
}

/// 上の頂点が一つの区間の列。左右の辺はどちらも `x` から始まる。
fn pointed_up(x: f32, z: f32, (left, right, depth): (f32, f32, f32), rows: i32) -> Band {
    Band { rows, left: Walk { from: fixed(x, COLUMN), step: fixed(left, COLUMN) }, right: Walk { from: fixed(x, COLUMN), step: fixed(right, COLUMN) }, depth: Walk { from: fixed(z, DEPTH), step: fixed(depth, DEPTH) } }
}

/// 三角形を行の区間に分けたものと、深度の一列ごとの増え方。当たらない形は `None`。
struct Shape {
    bands: [Option<Band>; 2],
    across: i32,
}

/// 上の頂点を `a` にした三角形 (巡り順は元のまま) と、その行。
fn shaped([a, b, c]: [&Vertex; 3], [top, second, third]: [i32; 3]) -> Option<Shape> {
    let [ax, _] = a.at;
    let [bx, _] = b.at;
    let [cx, _] = c.at;
    let flat = |across: f32, rise: f32, band: Band| (across > 0.0).then(|| Shape { bands: [Some(band), None], across: fixed(rise / across, DEPTH) });
    if top == second {
        let height = third.wrapping_sub(second);
        return flat(bx - ax, b.z - a.z, pointed_down([a, b, c], height));
    }
    if second == third {
        let height = second.wrapping_sub(top);
        let band = pointed_up(ax, a.z, ((cx - ax) / single(height), (bx - ax) / single(height), (c.z - a.z) / single(height)), height);
        // この形だけは、高さ 1 の三角形が当たらない。
        return flat(bx - cx, b.z - c.z, band).filter(|_| height != 1);
    }
    if top == third {
        // 上の左が `c`、右が `a`、下が `b`。
        return flat(ax - cx, a.z - c.z, pointed_down([c, a, b], second.wrapping_sub(top)));
    }
    let (upper, lower) = (second.wrapping_sub(top), third.wrapping_sub(top));
    let (near, far) = (bx - ax, cx - ax);
    let area = single(lower) * near - single(upper) * far;
    if area <= 0.0 {
        return None;
    }
    let across = fixed((single(lower) / area) * (b.z - a.z) - (single(upper) / area) * (c.z - a.z), DEPTH);
    let bands = if upper < lower { middle_right([a, b, c], upper, lower) } else { middle_left([a, b, c], upper, lower) };
    Some(Shape { bands: bands.map(Some), across })
}

/// 中の行の頂点が右 (`b`) にある三角形。長い辺は左の a-c。下の区間の左の辺は、上の累積でなく単精度の位置から作り直す。
fn middle_right([a, b, c]: [&Vertex; 3], upper: i32, lower: i32) -> [Band; 2] {
    let [ax, _] = a.at;
    let [bx, _] = b.at;
    let [cx, _] = c.at;
    let long = (cx - ax) / single(lower);
    let fall = (c.z - a.z) / single(lower);
    let top = pointed_up(ax, a.z, (long, (bx - ax) / single(upper), fall), upper);
    let rest = lower.wrapping_sub(upper);
    let left = Walk { from: fixed(single(upper) * long + ax, COLUMN), step: fixed(long, COLUMN) };
    let depth = Walk { from: top.depth.after(upper), step: top.depth.step };
    [top, Band { rows: rest, left, right: edge(bx, cx - bx, rest), depth }]
}

/// 中の行の頂点が左 (`c`) にある三角形。長い辺は右の a-b。
fn middle_left([a, b, c]: [&Vertex; 3], upper: i32, lower: i32) -> [Band; 2] {
    let [ax, _] = a.at;
    let [bx, _] = b.at;
    let [cx, _] = c.at;
    let long = (bx - ax) / single(upper);
    let top = pointed_up(ax, a.z, ((cx - ax) / single(lower), long, (c.z - a.z) / single(lower)), lower);
    let rest = upper.wrapping_sub(lower);
    let right = Walk { from: fixed(single(lower) * long + ax, COLUMN), step: fixed(long, COLUMN) };
    let depth = Walk { from: top.depth.after(lower), step: fixed((b.z - c.z) / single(rest), DEPTH) };
    [top, Band { rows: rest, left: edge(cx, bx - cx, rest), right, depth }]
}

/// 三角形が画素 `at` を覆えば、そこの深度。
pub(super) fn depth_at(corners: &[Vertex; 3], at: At) -> Option<f32> {
    let [first, second, third] = corners.each_ref();
    let [y0, y1, y2] = [first, second, third].map(|corner| row_of(corner.at[1]));
    if y0 == y1 && y1 == y2 {
        return None;
    }
    // 巡り順を保って、一番上の頂点を先にする。
    let (order, rows) = if y1 <= y0 && y1 <= y2 {
        ([second, third, first], [y1, y2, y0])
    } else if y2 <= y0 && y2 <= y1 {
        ([third, first, second], [y2, y0, y1])
    } else {
        ([first, second, third], [y0, y1, y2])
    };
    let Shape { bands, across } = shaped(order, rows)?;
    let [top, ..] = rows;
    let mut into = at.row.checked_sub(top).filter(|into| *into >= 0)?;
    for band in bands.into_iter().flatten() {
        if into < band.rows {
            return spot(&band, into, across, at.column);
        }
        into = into.wrapping_sub(band.rows.max(0));
    }
    None
}

/// 区間の `into` 番目の行の、列 `column` の深度。
fn spot(band: &Band, into: i32, across: i32, column: i32) -> Option<f32> {
    let (first, end) = (band.left.after(into) >> 16, band.right.after(into) >> 16);
    if column < first || column >= end {
        return None;
    }
    let depth = column.wrapping_sub(first).wrapping_mul(across).wrapping_add(band.depth.after(into));
    Some(narrow(f64::from(depth >> 8) / 65536.0))
}
