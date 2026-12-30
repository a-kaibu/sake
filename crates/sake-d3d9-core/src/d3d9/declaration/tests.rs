use proptest::prelude::*;

use super::plain_element;

/// 受ける値と境の値と端が混ざる欄。
fn field(limit: u8) -> impl Strategy<Value = u8> {
    prop_oneof![0..=limit, limit..=limit.saturating_add(2), any::<u8>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 欄の一つずつの条件が全て成り立つ要素だけを受ける。
    #[test]
    fn plain_elements_are_on_the_first_stream(stream in prop_oneof![Just(0u16), any::<u16>()], offset in any::<u16>(), kind in field(4), method in field(0), usage in field(13), index in any::<u8>()) {
        let [stream_low, stream_high] = stream.to_le_bytes();
        let [offset_low, offset_high] = offset.to_le_bytes();
        let element = [u32::from_le_bytes([stream_low, stream_high, offset_low, offset_high]), u32::from_le_bytes([kind, method, usage, index])];
        let plain = stream == 0 && offset.rem_euclid(4) == 0 && (0..=4).contains(&kind) && method == 0 && (0..=13).contains(&usage);
        prop_assert_eq!(plain_element(element), plain);
    }
}
