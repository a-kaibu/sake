//! 行列の関数の列を、行列の並びを持つだけの小さなモデルと比べる。要素の計算は `sake-gdiplus-rules` が確かめるので、ここでは引数の確かめの順、
//! 状態の番号、物の増減、ゲストのメモリの読み書きを確かめる。

use proptest::prelude::*;

use super::*;

mod model;

use crate::testing::{Mapped, PLACES};
use model::{Call, Model};

/// どの列も、答え・表・メモリがモデルと同じになる。
fn check(running: bool, calls: &[Call], filled: &[u8]) {
    let (mut memory, mut matrices, mut made) = (Mapped::new(filled), BTreeMap::new(), 0);
    let mut model = Model::new(running, memory.clone());
    for call in calls {
        let state = State { running, made: &mut made, matrices: &mut matrices, guest: memory.guest(), arithmetic: Arithmetic::Nearest };
        let got = call.make(state, &model);
        let expected = model.apply(call);
        assert_eq!(got, expected, "{call:?}");
        assert_eq!(memory, model.memory, "{call:?}");
        assert_eq!(matrices.len(), model.matrices.len(), "{call:?}");
        for (handle, matrix) in &matrices {
            let bits = |m: &Matrix| m.elements().map(Real::bits);
            assert_eq!(Some(bits(matrix)), model.matrices.get(handle).map(bits), "{call:?}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn any_calls_match_the_model(
        running in prop::bool::weighted(0.9),
        calls in prop::collection::vec(model::call(), 1..24),
        filled in prop::collection::vec(prop::sample::select(vec![0_u8, 0, 0x3f, 0x40, 0x80, 1]), PLACES),
    ) {
        check(running, &calls, &filled);
    }
}

#[test]
fn a_matrix_with_nan_equals_itself() {
    let nan = f32::NAN.to_bits();
    let out = model::Place::At(0);
    let calls = [
        model::Call::Create2([nan; 6], out),
        model::Call::Equal(model::Which::Live(0), model::Which::Live(0), model::Place::At(1)),
    ];
    check(true, &calls, &[0; PLACES]);
}
