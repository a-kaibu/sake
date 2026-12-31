//! プログラムの `gl_NormalMatrix`。互換パックはモデルビューの行列を、行を選び替える掃き出し法で逆にして転置する
//! (guest/gl2normal。固定の機能の法線の逆行列とは下の桁が違う)。

use sake_num::{Absent, OrAbsent as _};

use super::Matrix;

/// 掃き出し法の一行。左の 4 つが元の行列、右の 4 つが逆行列になる。
type Row = [f32; 8];

/// 行 `row` の `at` 番の値。
fn part(row: Option<&Row>, at: usize) -> f32 {
    row.and_then(|row| row.get(at)).copied().absent(Absent::PastEnd, 0.0)
}

/// 列 `col` の絶対値が大きい行を、下から順に上へ送る。
fn pivot(rows: &mut [Row; 4], col: usize) {
    for below in (col.saturating_add(1)..4).rev() {
        let above = below.saturating_sub(1);
        if part(rows.get(below), col).abs() > part(rows.get(above), col).abs() {
            rows.swap(below, above);
        }
    }
}

impl Matrix {
    /// 左上の 3x3 が `gl_NormalMatrix` の行列。
    ///
    /// # 契約
    /// - 拒む: 逆の無い行列は `None` @test(normal_matrices_undo_the_matrix)
    /// - 後: 逆行列の転置 @test(normal_matrices_undo_the_matrix) @test(sake::guests gl2normal::the_default_host_matches_windows)
    #[must_use]
    pub fn normal_matrix(&self) -> Option<Matrix> {
        let columns = self.0;
        let mut rows: [Row; 4] = [[0.0; 8]; 4];
        for (at, row) in rows.iter_mut().enumerate() {
            for (value, column) in row.iter_mut().zip(columns) {
                *value = column.get(at).copied().absent(Absent::PastEnd, 0.0);
            }
            for (col, value) in row.iter_mut().skip(4).enumerate() {
                *value = if col == at { 1.0 } else { 0.0 };
            }
        }
        for col in 0..4 {
            pivot(&mut rows, col);
            let top = rows.get(col).copied().absent(Absent::PastEnd, [0.0; 8]);
            let lead = part(Some(&top), col);
            if lead == 0.0 {
                return None;
            }
            for row in rows.iter_mut().skip(col.saturating_add(1)) {
                let times = part(Some(row), col) / lead;
                for (value, above) in row.iter_mut().zip(top).skip(col.saturating_add(1)) {
                    *value -= times * above;
                }
            }
        }
        for col in (0..4).rev() {
            let scale = 1.0 / part(rows.get(col), col);
            for row in rows.iter_mut().skip(col).take(1) {
                for value in row.iter_mut().skip(4) {
                    *value *= scale;
                }
            }
            let done = rows.get(col).copied().absent(Absent::PastEnd, [0.0; 8]);
            for row in rows.iter_mut().take(col) {
                let times = part(Some(row), col);
                for (value, below) in row.iter_mut().zip(done).skip(4) {
                    *value -= below * times;
                }
            }
        }
        Some(Matrix(rows.map(|[_, _, _, _, x, y, z, w]| [x, y, z, w])))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Matrix;

    proptest! {
        /// 逆の転置の列は、元の行列の列との内積が単位行列になる。
        #[test]
        fn normal_matrices_undo_the_matrix(diagonal in [1.0f32..4.0, 1.0f32..4.0, 1.0f32..4.0], shear in -0.25f32..0.25) {
            let [x, y, z] = diagonal;
            let matrix = Matrix([[x, shear, 0.0, 0.0], [0.0, y, shear, 0.0], [shear, 0.0, z, 0.0], [shear, shear, shear, 1.0]]);
            let made = matrix.normal_matrix().unwrap();
            for (at, inverse) in made.0.iter().take(3).enumerate() {
                for (other, column) in matrix.0.iter().take(3).enumerate() {
                    let dot: f32 = inverse.iter().zip(column).take(3).map(|(a, b)| a * b).sum();
                    let wanted = if at == other { 1.0 } else { 0.0 };
                    prop_assert!((dot - wanted).abs() < 1e-4, "{} {} {}", at, other, dot);
                }
            }
            prop_assert_eq!(Matrix([[0.0; 4]; 4]).normal_matrix(), None);
        }
    }
}
