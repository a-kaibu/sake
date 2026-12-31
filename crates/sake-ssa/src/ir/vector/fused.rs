//! 欄ごとの一度丸めの積和の評価。

use sake_arm64::fp::{Control, Env, Precision, Status, multiply_add};
use sake_cpu::ieee::Size;
use sake_cpu::sse::lanes::lane;
use sake_isa::Operands;

use super::lane_of;
use super::ops::build;

/// 欄ごとの積和の答え。参照実行器の軟らかい浮動小数点で求める。NaN の欄は、他の浮動小数点の演算の評価と同じ決まった NaN (FPCR.DN)。
pub(super) fn fused(size: Size, [a, b, c]: [u128; 3]) -> u128 {
    let precision = match size {
        Size::Single => Precision::Single,
        Size::Double => Precision::Double,
    };
    build(lane_of(size), |at| {
        let [a, b, c] = [a, b, c].map(|value| lane(value, lane_of(size), at));
        multiply_add(precision, c, Operands { a, b }, &mut Env { control: Control::from_register(1 << 25), status: Status::from_register(0) })
    })
}
