//! 意味の名前とレジスタの番号は、32 ビットに収まらなければ別の番号に読み替えず断る。

use std::rc::Rc;

use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};
use sake_hlsl::{Entry, Halted, Order, Refusal, compile};
use sake_shader::preprocess::{Naming, State};

/// 画素のシェーダー `source` の翻訳が、番号の大きさで断られるか。
fn too_large(source: &str) -> bool {
    let state = State::new(Rc::from(source.as_bytes()), b"numbers", Vec::new(), false);
    let order = Order { target: b"ps_4_0", entry: Entry::Named(b"main"), flags: 0, effect: 0, torn: None, naming: Naming::Ascii, defines: &[] };
    matches!(compile(state, order), Err(Halted::Refused(Refusal::LargeNumber)))
}

/// 入力の意味の名前に番号 `number` を付けたソース。
fn semantic(number: u64) -> String {
    format!("float4 main(float4 a : TEXCOORD{number}) : SV_Target {{ return a; }}")
}

/// 定数のレジスタに番号 `number` を付けたソース。
fn register(number: &str) -> String {
    format!("float4 a : register({number}); float4 main() : SV_Target {{ return a; }}")
}

#[test]
fn a_register_offset_is_never_replaced_by_zero() {
    assert!(!too_large(&register("c1[2]")));
    assert!(too_large(&register("c4294967295[1]")));
    assert!(too_large(&register("c1[-1]")));
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn a_number_beyond_32_bits_is_refused(number in any::<u64>(), shift in 0..64u32) {
        let number = number >> shift;
        let beyond = u32::try_from(number).is_err();
        prop_assert_eq!(too_large(&semantic(number)), beyond);
        prop_assert_eq!(too_large(&register(&format!("c{number}"))), beyond);
    }
}
