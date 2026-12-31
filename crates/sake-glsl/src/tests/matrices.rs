//! 行列の型の性質。

use proptest::prelude::*;

use super::pair;
use crate::{Kind, Linked, Refused};

/// 列と行が 2 から 4 の行列の型。
fn matrix() -> impl Strategy<Value = Kind> {
    (2u8..=4, 2u8..=4).prop_filter_map("matrix", |(columns, rows)| Kind::matrix(columns, rows))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 行列の組み立て (大きさを変えた写しも) と、行列・ベクトルの積は、大きさが合えば命令になり、合わなければ失敗する。
    #[test]
    fn matrices_of_every_size_are_built(made in matrix(), other in matrix(), from_matrix in any::<bool>(), before in any::<bool>(), size in 2u8..=4) {
        let (columns, rows) = made.shape().unwrap();
        prop_assert_eq!(made.components(), columns.saturating_mul(rows));
        prop_assert_eq!(made.registers(), columns);
        let (across, down) = other.shape().unwrap();
        let argument = if from_matrix { format!("mat{across}x{down}(2.0)") } else { "0.5".to_owned() };
        // `m * v` は v が列の数の大きさで答えが行の数、`v * m` はその逆。
        let (needed, answered) = if before { (rows, columns) } else { (columns, rows) };
        let vector = format!("vec{size}(1.0)");
        let product = if before { format!("{vector} * m") } else { format!("m * {vector}") };
        let text = format!("#version 120\nvarying mat{columns}x{rows} v; void main() {{ mat{columns}x{rows} m = mat{columns}x{rows}({argument}) + v; vec{answered} p = {product}; gl_FragColor = vec4(p.x); }}");
        let linked = pair(&format!("#version 120\nvarying mat{columns}x{rows} v; void main() {{ v = mat{columns}x{rows}(1.0); gl_Position = ftransform(); }}"), &text);
        if size == needed {
            prop_assert_eq!(linked.and_then(Linked::build).map(drop), Ok(()), "{}", text);
        } else {
            prop_assert_eq!(linked.map(drop), Err(Refused::Invalid), "{}", text);
        }
    }

    /// 積は左の列の数と右の行の数が同じ行列どうしだけが命令になる。
    #[test]
    fn matrices_multiply_when_they_meet(left in matrix(), right in matrix()) {
        let (columns, rows) = left.shape().unwrap();
        let (across, down) = right.shape().unwrap();
        let text = format!("#version 120\nuniform mat{columns}x{rows} a; uniform mat{across}x{down} b; void main() {{ mat{across}x{rows} p = a * b; p = outerProduct(vec{rows}(1.0), vec{across}(1.0)); mat{rows}x{across} t = transpose(p); gl_FragColor = vec4(t[0].x, p[0].x, matrixCompMult(a, a)[1].x, 1.0); }}");
        let linked = pair("void main() { gl_Position = ftransform(); }", &text);
        if columns == down {
            prop_assert_eq!(linked.and_then(Linked::build).map(drop), Ok(()), "{}", text);
        } else {
            prop_assert_eq!(linked.map(drop), Err(Refused::Invalid), "{}", text);
        }
    }
}
