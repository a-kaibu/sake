//! 集まりの分け方の証明。

use super::{Model, model_of};

/// 家族の分け方の番号は、0 だけが活字の家族。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_family_models() {
    let number: u32 = kani::any();
    assert_eq!(model_of(number) == Model::Typographic, number == 0);
}
