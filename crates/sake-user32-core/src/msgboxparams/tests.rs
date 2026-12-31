//! MSGBOXPARAMS の読み方の性質: 欄から組み立てたバイトを読むと元の欄に戻る。

use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::{SIZE, Source, params};

/// NULL・資源の番号・番地の混ざる文字列の引数の語と、その指すもの。
fn source() -> impl Strategy<Value = (u32, Source)> {
    prop_oneof![
        Just((0, Source::Null)),
        (1u16..=u16::MAX).prop_map(|id| (u32::from(id), Source::Resource(id))),
        (0x1_0000u32..).prop_map(|at| (at, Source::Text(Va::new(at)))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 大きさの欄と使わない欄が何でも、持ち主・モジュール・本文・題・旗の欄が読める。
    #[test]
    fn the_fields_are_read_back(size in any::<u32>(), owner in any::<u32>(), instance in any::<u32>(), text in source(), caption in source(), style in any::<u32>(), rest in any::<[u32; 4]>()) {
        let [icon, help, callback, language] = rest;
        let words = [size, owner, instance, text.0, caption.0, style, icon, help, callback, language];
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let bytes: [u8; SIZE] = bytes.try_into().map_err(|_| TestCaseError::fail("大きさ"))?;
        let read = params(&bytes);
        prop_assert_eq!((read.owner, read.instance, read.text, read.caption, read.style), (owner, instance, text.1, caption.1, style));
    }
}
