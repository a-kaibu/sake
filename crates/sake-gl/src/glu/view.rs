//! 行列と表示の範囲で点を写す (gluProject)。

use super::*;

/// gluProject と gluUnProject の行列と窓。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// モデルビューの行列。
    pub model: Columns,
    /// 投影の行列。
    pub projection: Columns,
    /// 窓。
    pub port: Port,
}

/// 行列 `matrix` を列ベクトル `vector` に掛ける。
///
/// # 契約
/// - 後: 列の一次結合 @test(projected_points_come_back)
#[flux_rs::spec(fn(&Columns, [f64; 4]) -> [f64; 4])]
pub(super) fn apply(matrix: &Columns, [x, y, z, w]: [f64; 4]) -> [f64; 4] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = *matrix;
    [x * a + y * e + z * i + w * m, x * b + y * f + z * j + w * n, x * c + y * g + z * k + w * o, x * d + y * h + z * l + w * p]
}

/// 掃き出し法の逆行列 (部分の軸の入れ替えつき)。
///
/// # 契約
/// - 拒む: 軸が 0 になれば `None` @test(a_singular_matrix_has_no_inverse)
/// - 後: 逆行列 @test(projected_points_come_back)
#[flux_rs::spec(fn(&Columns) -> Option<Columns>)]
pub(super) fn inverse(matrix: &Columns) -> Option<Columns> {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = *matrix;
    let mut work = [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]];
    let mut made = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    for column in 0..4_usize {
        let mut pivot = column;
        for row in column.saturating_add(1)..4 {
            if entry(&work, row, column).abs() > entry(&work, pivot, column).abs() {
                pivot = row;
            }
        }
        work.swap(column, pivot);
        made.swap(column, pivot);
        let size = entry(&work, column, column);
        if size == 0.0 {
            return None;
        }
        for row in [&mut work, &mut made] {
            if let Some(row) = row.get_mut(column) {
                *row = row.map(|value| value / size);
            }
        }
        let (Some(&base), Some(&carried)) = (work.get(column), made.get(column)) else { return None };
        for row in 0..4 {
            if row != column {
                let factor = entry(&work, row, column);
                if let (Some(from), Some(into)) = (work.get_mut(row), made.get_mut(row)) {
                    *from = core::array::from_fn(|at| value(from, at) - value(&base, at) * factor);
                    *into = core::array::from_fn(|at| value(into, at) - value(&carried, at) * factor);
                }
            }
        }
    }
    let mut flat = [0.0; 16];
    for (out, value) in flat.iter_mut().zip(made.iter().flatten()) {
        *out = *value;
    }
    Some(flat)
}

/// 行の `at` 番目。
///
/// # 契約
/// - 後: その値、範囲の外なら 0 @test(projected_points_come_back)
#[flux_rs::spec(fn(&[f64; 4], usize) -> f64)]
pub(super) fn value(row: &[f64; 4], at: usize) -> f64 {
    row.get(at).copied().absent(Absent::PastEnd, 0.0)
}

/// 表の `row` 行 `column` 列。
///
/// # 契約
/// - 後: その値、範囲の外なら 0 @test(projected_points_come_back)
#[flux_rs::spec(fn(&[[f64; 4]; 4], usize, usize) -> f64)]
pub(super) fn entry(table: &[[f64; 4]; 4], row: usize, column: usize) -> f64 {
    value(table.get(row).absent(Absent::PastEnd, &[0.0; 4]), column)
}

/// 数でない答えは、x86 の既定の NaN (どの目標でも同じビット) にする。
///
/// # 契約
/// - 後: NaN でなければ同じ値 @test(a_missing_number_has_one_shape)
#[flux_rs::spec(fn(f64) -> f64)]
pub(super) const fn settled(value: f64) -> f64 {
    if value.is_nan() { f64::from_bits(0xfff8_0000_0000_0000) } else { value }
}

impl View {
    /// 物の座標の点を窓の座標にする (gluProject)。
    ///
    /// # 契約
    /// - 拒む: 同次の座標が 0 なら `None` @test(a_point_on_the_eye_is_not_projected)
    /// - 後: 窓の座標と深さ @test(projected_points_come_back)
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f64; 3]) -> Option<[f64; 3]>)]
    pub fn project(&self, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
        let [x, y, z, w] = apply(&self.projection, apply(&self.model, [x, y, z, 1.0]));
        if w == 0.0 {
            return None;
        }
        let [x, y, z] = [x / w, y / w, z / w].map(|part| part * 0.5 + 0.5);
        let Port { x: left, y: bottom, width, height } = self.port;
        Some([x * f64::from(width) + f64::from(left), y * f64::from(height) + f64::from(bottom), z].map(settled))
    }

    /// 窓の座標の点を物の座標にする (gluUnProject)。
    ///
    /// # 契約
    /// - 拒む: 行列の積に逆が無いか、同次の座標が 0 なら `None` @test(a_singular_matrix_has_no_inverse)
    /// - 後: 物の座標 @test(projected_points_come_back)
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f64; 3]) -> Option<[f64; 3]>)]
    pub fn unproject(&self, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = self.model;
        let mut combined = [0.0; 16];
        for (column, part) in combined.as_chunks_mut::<4>().0.iter_mut().zip([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]]) {
            *column = apply(&self.projection, part);
        }
        let back = inverse(&combined)?;
        let Port { x: left, y: bottom, width, height } = self.port;
        let across = (x - f64::from(left)) / f64::from(width);
        let up = (y - f64::from(bottom)) / f64::from(height);
        let [x, y, z, w] = apply(&back, [across * 2.0 - 1.0, up * 2.0 - 1.0, z * 2.0 - 1.0, 1.0]);
        if w == 0.0 {
            return None;
        }
        Some([x / w, y / w, z / w].map(settled))
    }
}
