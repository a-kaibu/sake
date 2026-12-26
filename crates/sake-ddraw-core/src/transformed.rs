//! IDirect3DViewport::TransformVertices の計算: 行ベクトルと行列の積、外側の符号、出る頂点を囲む矩形 (guest/d3d6part.golden)。

use sake_raster::single::trunc_i32;

/// D3DTRANSFORM_CLIPPED。
const CLIPPED: u32 = 1;
/// D3DTRANSFORM_UNCLIPPED。
const UNCLIPPED: u32 = 2;
/// 囲む矩形を広げる画素の数。
const GROWN: i32 = 2;

/// 切り取るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clipping {
    /// 箱の外の頂点は位置を書かず、符号と同次の座標を返す。
    Clipped,
    /// 全ての頂点を書く。
    Unclipped,
}

impl Clipping {
    /// dwFlags の下の 2 ビットが 0 なら E_INVALIDARG。両方あれば切り取らない。ほかのビットは見ない。
    #[must_use]
    pub const fn of_flags(flags: u32) -> Option<Self> {
        if flags & UNCLIPPED != 0 {
            Some(Self::Unclipped)
        } else if flags & CLIPPED != 0 {
            Some(Self::Clipped)
        } else {
            None
        }
    }
}

/// 点 (x, y, z, 1) を左から行ベクトルとして行列に掛ける。
#[must_use]
pub fn through([x, y, z]: [f32; 3], matrix: &[f32; 16]) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for (part, row) in [x, y, z, 1.0].iter().zip(matrix.as_chunks::<4>().0) {
        for (slot, cell) in out.iter_mut().zip(row) {
            *slot += part * cell;
        }
    }
    out
}

/// 一番近い整数。ちょうど半分は奇数の側。
#[must_use]
pub fn rounded(value: f32) -> i32 {
    let below = value.floor();
    let rest = value - below;
    let base = trunc_i32(below);
    if rest > 0.5 || (rest >= 0.5 && base & 1 == 0) { base.saturating_add(1) } else { base }
}

/// 返す矩形 (左・上・右・下)。前の矩形と画面の座標の点を丸めて囲む矩形を、2 画素ずつ広げて、左と上は視野の左上より小さく、右と下は
/// 視野の右下より大きくしない。点が無くても広がる。
#[must_use]
pub fn extent(before: [i32; 4], points: &[[f32; 2]], (left, top, right, bottom): (i32, i32, i32, i32)) -> [i32; 4] {
    let [mut x1, mut y1, mut x2, mut y2] = before;
    for [x, y] in points {
        let [x, y] = [rounded(*x), rounded(*y)];
        x1 = x1.min(x);
        y1 = y1.min(y);
        x2 = x2.max(x);
        y2 = y2.max(y);
    }
    [x1.saturating_sub(GROWN).max(left), y1.saturating_sub(GROWN).max(top), x2.saturating_add(GROWN).min(right), y2.saturating_add(GROWN).min(bottom)]
}

#[cfg(test)]
mod tests;
