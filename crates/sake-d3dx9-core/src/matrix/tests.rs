//! 行列の性質。小さな整数の行列は単精度で丸めなしに計算できるので、整数で一つずつ計算した答えと比べる。

use proptest::prelude::*;
use sake_float::Single;

use super::{determinant, flat, identity, inverse, multiply, read, scaling, translation, transpose, transpose_in_place};
use crate::samples::{config, floats, matrices_close, matrix, rows, single, small, value, values};

type Whole = [[i16; 4]; 4];

fn whole() -> impl Strategy<Value = Whole> {
    prop::array::uniform4(prop::array::uniform4(small()))
}

fn product(left: Whole, right: Whole) -> [[f32; 4]; 4] {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| (0..4).map(|k| f32::from(left[row][k]) * f32::from(right[k][column])).sum::<f32>() + 0.0)
    })
}

/// 余因子で開いた行列式 (64 ビットの整数)。
fn expanded(rows: &[Vec<i64>]) -> i64 {
    if rows.len() == 1 {
        return rows[0][0];
    }
    (0..rows.len())
        .map(|column| {
            let minor: Vec<Vec<i64>> = rows[1..].iter().map(|row| row.iter().enumerate().filter(|(at, _)| *at != column).map(|(_, x)| *x).collect()).collect();
            let sign = if column.is_multiple_of(2) { 1 } else { -1 };
            i64::wrapping_mul(sign, i64::wrapping_mul(rows[0][column], expanded(&minor)))
        })
        .fold(0, i64::wrapping_add)
}

/// 行の足し引きだけで作った、行列式が 1 の整数の行列。逆行列も整数になる。
fn unimodular() -> impl Strategy<Value = Whole> {
    prop::collection::vec((0usize..4, 0usize..4, -2i16..=2), 0..6).prop_map(|steps| {
        let mut rows: Whole = std::array::from_fn(|row| std::array::from_fn(|column| i16::from(row == column)));
        for (to, from, times) in steps {
            if to != from {
                let added = rows[from];
                for (cell, add) in rows[to].iter_mut().zip(added) {
                    *cell = cell.saturating_add(add.saturating_mul(times));
                }
            }
        }
        rows
    })
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn multiply_matches_the_whole_number_product(left in whole(), right in whole()) {
        let answer = rows(multiply(&matrix(left), &matrix(right)));
        let expected = product(left, right);
        for (row, expected) in answer.into_iter().zip(expected) {
            for (cell, expected) in row.into_iter().zip(expected) {
                prop_assert!(cell == expected, "{cell} != {expected}");
            }
        }
    }

    #[test]
    fn determinant_matches_the_cofactor_expansion(rows in whole()) {
        let expected: Vec<Vec<i64>> = rows.iter().map(|row| row.iter().map(|x| i64::from(*x)).collect()).collect();
        let answer = f64::from(value(determinant(matrix(rows))));
        let expected = i32::try_from(expanded(&expected)).map(f64::from);
        let Ok(expected) = expected else { return Err(TestCaseError::fail("行列式は 2^31 より小さい")) };
        prop_assert!((answer - expected).abs() <= expected.abs() * 1e-4 + 16.0, "{answer} != {expected}");
    }

    #[test]
    fn inverse_undoes_the_matrix(rows_in in unimodular()) {
        let given = matrix(rows_in);
        let answer = inverse(given);
        prop_assert!((value(answer.determinant) - 1.0).abs() < 1e-3);
        let Some(back) = answer.matrix else { return Err(TestCaseError::fail("逆行列が無い")) };
        prop_assert!(matrices_close(multiply(&given, &back), identity(floats()), 1e-2), "{:?}", rows(multiply(&given, &back)));
    }

    /// 同じ行が二つある行列は、逆行列が無い。
    #[test]
    fn equal_rows_have_no_inverse(mut rows in whole(), from in 0usize..4, to in 0usize..4) {
        prop_assume!(from != to);
        rows[to] = rows[from];
        prop_assert_eq!(value(determinant(matrix(rows))), 0.0);
        prop_assert!(inverse(matrix(rows)).matrix.is_none());
    }

    #[test]
    fn lanes_keep_every_word(words in prop::array::uniform16(any::<u32>())) {
        let given = read(floats(), words);
        prop_assert_eq!(flat(given).map(Single::bits), words);
        let turned = transpose(given);
        for (row, cells) in words.as_chunks::<4>().0.iter().enumerate() {
            for (column, word) in cells.iter().enumerate() {
                prop_assert_eq!(turned[column][row].bits(), *word);
                // 書き戻しの前の写しは、SNaN を静かにするほかは変えない。
                prop_assert_eq!(transpose_in_place(given)[column][row].bits() | 0x0040_0000, word | 0x0040_0000);
            }
        }
    }

    /// 平行移動は足し合わさり、拡大は掛け合わさる。
    #[test]
    fn translations_add_and_scalings_multiply(a in prop::array::uniform3(small()), b in prop::array::uniform3(small())) {
        let at = |v: [i16; 3]| v.map(|x| single(f32::from(x)));
        let ([ax, ay, az], [bx, by, bz]) = (at(a), at(b));
        let moved = multiply(&translation(floats(), ax, ay, az), &translation(floats(), bx, by, bz));
        let sum: [f32; 3] = std::array::from_fn(|i| f32::from(a[i]) + f32::from(b[i]));
        prop_assert_eq!(values([moved[3][0], moved[3][1], moved[3][2]]), sum);
        let grown = multiply(&scaling(floats(), ax, ay, az), &scaling(floats(), bx, by, bz));
        for i in 0..3 {
            prop_assert!(value(grown[i][i]) == f32::from(a[i]) * f32::from(b[i]));
        }
    }
}
