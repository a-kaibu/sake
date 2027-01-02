//! `/proc/sys/kernel/random` の識別子。

/// 乱数 `bytes` から作る版 4 の UUID の一行。
///
/// # 契約
/// - 後: 8-4-4-4-12 桁の小文字の 16 進と改行。版の桁は 4、変種の桁は 8・9・a・b で、他の 122 ビットは `bytes` のまま @test(sake-linux-core system::identifier::tests::an_identifier_keeps_the_random_bits)
#[must_use]
pub fn identifier(bytes: [u8; 16]) -> Vec<u8> {
    // (版と変種の分だけ、乱数を置き換える)
    let value = u128::from_be_bytes(bytes) & !(0xF << 76 | 0x3 << 62) | 0x4 << 76 | 0x2 << 62;
    let digits = format!("{value:032x}");
    let mut text = Vec::with_capacity(37);
    for (at, digit) in digits.bytes().enumerate() {
        if matches!(at, 8 | 12 | 16 | 20) {
            text.push(b'-');
        }
        text.push(digit);
    }
    text.push(b'\n');
    text
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn an_identifier_keeps_the_random_bits(bytes: [u8; 16]) {
            let text = identifier(bytes);
            prop_assert_eq!(text.len(), 37);
            prop_assert_eq!([text[8], text[13], text[18], text[23], text[36]], *b"----\n");
            prop_assert_eq!(text[14], b'4');
            prop_assert!(matches!(text[19], b'8' | b'9' | b'a' | b'b'));
            let hex: Vec<u8> = text.iter().copied().filter(u8::is_ascii_hexdigit).collect();
            let read: Vec<u8> = hex.chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect();
            for (at, (got, given)) in read.iter().zip(bytes).enumerate() {
                let kept = match at {
                    6 => 0x0F,
                    8 => 0x3F,
                    _ => 0xFF,
                };
                prop_assert_eq!(got & kept, given & kept);
            }
        }
    }
}
