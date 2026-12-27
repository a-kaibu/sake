//! 検査和の性質。Windows 実機との照合は sake の guest/checksum.c の縦断試験。

use proptest::prelude::*;

use super::{Cut, FIELD, Header, header, image_sum, summed, Sums, sums, Mapped};

/// 16 ビットの語の 1 の補数の和の、素直な計算。
fn model(bytes: &[u8]) -> u32 {
    let total: u64 = bytes
        .chunks(2)
        .map(|pair| u64::from(pair.first().copied().unwrap_or(0)) | (u64::from(pair.get(1).copied().unwrap_or(0)) << 8))
        .fold(0, u64::saturating_add);
    let mut sum = total;
    while sum > 0xFFFF {
        sum = (sum & 0xFFFF).saturating_add(sum >> 16);
    }
    u32::try_from(sum).unwrap_or(u32::MAX)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 和は、素直な語の和の桁上がりを足し戻したものと同じ。
    #[test]
    fn a_sum_matches_the_model(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        prop_assert_eq!(summed(0, &bytes), model(&bytes));
    }

    /// 欄の 4 バイトを書き換えても、欄を除いた和は変わらない。
    #[test]
    fn the_field_does_not_count(mut image in proptest::collection::vec(any::<u8>(), 0x60..0x100), at in 0usize..2, field in any::<[u8; 4]>()) {
        let before = image_sum(&image, at);
        let start = FIELD.saturating_add(at);
        if let Some(slot) = image.get_mut(start..start.saturating_add(4)) {
            slot.copy_from_slice(&field);
        }
        prop_assert_eq!(image_sum(&image, at), before);
    }

    /// 欄の前で終わる像は断り、どんな像でも落ちない。
    #[test]
    fn a_cut_image_is_refused(image in proptest::collection::vec(any::<u8>(), 0..0x58)) {
        prop_assert!(matches!(image_sum(&image, 0), Err(Cut::HeaderCutShort)));
        prop_assert!(matches!(header(&image), Header::Missing | Header::Unknown | Header::Found(_)));
    }
}

proptest! {
    #[test]
    fn images_without_headers_answer_no_address(image in proptest::collection::vec(any::<u8>(), 0..0x40), base in any::<u32>(), length in any::<u32>()) {
        let answer = sums(&image, Mapped { base, length }).unwrap();
        prop_assert_eq!(answer, Sums { stored: 0, computed: summed(0, &image).wrapping_add(length), header: 0 });
    }
}
