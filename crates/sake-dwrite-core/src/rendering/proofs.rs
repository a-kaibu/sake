//! 描画の設定の Kani の証明。

use sake_winapi::step::Answer;
use super::{Modes, Params, Shown};

/// 任意の描画の設定の値。
fn any_params() -> Params {
    Params { gamma: kani::any(), contrast: kani::any(), gray: kani::any(), level: kani::any(), geometry: kani::any(), mode: kani::any(), fit: kani::any() }
}

/// 小数の三つの範囲と番号の範囲を全て満たす組だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_ranges() {
    let params = any_params();
    let real = |bits: u32| f32::from_bits(bits);
    let shared = real(params.gamma) > 0.0
        && real(params.gamma) <= 256.0
        && real(params.contrast) >= 0.0
        && real(params.gray) >= 0.0
        && real(params.level) >= 0.0
        && params.geometry < 3
        && params.fit < 3;
    assert_eq!(params.accepted(Modes::Old), shared && params.mode < 7);
    assert_eq!(params.accepted(Modes::New), shared && params.mode < 8);
    if params.accepted(Modes::New) {
        assert!(params.old_mode() < 7);
        assert!(params.old_mode() == params.mode || (params.mode, params.old_mode()) == (7, 5));
    }
}

/// 描画の設定の読む方法は、小数なら同じ語を ST(0) で、番号なら EAX で返す。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_answers() {
    let params = any_params();
    single(params.shown(Shown::Gamma), params.gamma);
    single(params.shown(Shown::Contrast), params.contrast);
    single(params.shown(Shown::Gray), params.gray);
    single(params.shown(Shown::Level), params.level);
    number(params.shown(Shown::Geometry), params.geometry);
    number(params.shown(Shown::Mode), params.mode);
    number(params.shown(Shown::OldMode), if params.mode == 7 { 5 } else { params.mode });
    number(params.shown(Shown::Fit), params.fit);
}

/// ST(0) の答え。
fn single(answer: Answer, bits: u32) {
    assert!(answer.single && answer.value == bits);
}

/// EAX の答え。
fn number(answer: Answer, number: u32) {
    assert!(!answer.single && answer.value == number);
}
