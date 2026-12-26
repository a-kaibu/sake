use super::Format;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 浮動小数点の形は、書いたバイトの成分を読み、残りは (0, 0, 0, 1)。
    #[test]
    fn floats_read_back(words in any::<[u32; 4]>()) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        for (number, count) in [(0, 1_usize), (1, 2), (2, 3), (3, 4)] {
            let got = Format::of(number).unwrap().read(&bytes).unwrap();
            for (lane, value) in got.iter().enumerate() {
                let want = if lane < count { words[lane] } else if lane == 3 { 1.0_f32.to_bits() } else { 0 };
                prop_assert_eq!(value.to_bits(), want);
            }
        }
    }

    /// SHORT は符号つきの整数、UBYTE4 は符号の無いバイトのまま、D3DCOLOR は赤・緑・青・不透明度の順。
    #[test]
    fn packed_formats_read_their_numbers(shorts in any::<[i16; 4]>(), color in any::<u32>()) {
        let bytes: Vec<u8> = shorts.iter().flat_map(|short| short.to_le_bytes()).collect();
        prop_assert_eq!(Format::Short4.read(&bytes).unwrap(), shorts.map(f32::from));
        prop_assert_eq!(Format::Short2.read(&bytes).unwrap(), [f32::from(shorts[0]), f32::from(shorts[1]), 0.0, 1.0]);
        let [blue, green, red, alpha] = color.to_le_bytes();
        prop_assert_eq!(Format::Bytes4.read(&color.to_le_bytes()).unwrap(), [blue, green, red, alpha].map(f32::from));
        prop_assert_eq!(Format::Color.read(&color.to_le_bytes()).unwrap(), [red, green, blue, alpha].map(|byte| f32::from(byte) * (1.0 / 255.0)));
    }

    /// 足りないバイトは読まない。
    #[test]
    fn short_bytes_are_refused(number in 0_u32..8, bytes in proptest::collection::vec(any::<u8>(), 0..20)) {
        let format = Format::of(number).unwrap();
        prop_assert_eq!(format.read(&bytes).is_some(), bytes.len() >= usize::try_from(format.size()).unwrap());
    }
}
