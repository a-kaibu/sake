use proptest::prelude::*;

use super::*;
use crate::file::tests::guest_file;

/// `whole` の後ろの塊を持ち、二つ目の IFD が `inner` を指す Exif の APP1 を持つ JPEG。
fn wrapped(whole: &[u8], inner: &[u8]) -> Vec<u8> {
    let entries: [(u16, u32); 2] = [(DATA_AT, 44), (DATA_LEN, u32::try_from(inner.len()).unwrap())];
    let mut tiff = b"II*\0\x08\0\0\0\0\0\x0e\0\0\0\x02\0".to_vec();
    for (tag, value) in entries {
        tiff.extend(tag.to_le_bytes());
        tiff.extend([4, 0, 1, 0, 0, 0]);
        tiff.extend(value.to_le_bytes());
    }
    tiff.extend([0; 4]);
    tiff.extend(inner);
    let mut data = whole.get(..2).unwrap().to_vec();
    data.extend([0xff, 0xe1]);
    data.extend(u16::try_from(tiff.len().saturating_add(8)).unwrap().to_be_bytes());
    data.extend(b"Exif\0\0");
    data.extend(tiff);
    data.extend(whole.get(2..).unwrap());
    data
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// 縮小の絵は、画素の数が主の絵を超えないときだけ返る。
    #[test]
    fn a_thumbnail_never_has_more_pixels_than_the_main_picture(width in 0_u32..64, height in 0_u32..64) {
        let inner = guest_file("jpeg");
        let own = read(&inner, Shrink::Whole).unwrap().size;
        let answered = thumbnail(&wrapped(&inner, &inner), Size { width, height });
        let fits = area(own) <= area(Size { width, height });
        prop_assert_eq!(matches!(answered, Thumb::Made(_)), fits);
        prop_assert_eq!(matches!(answered, Thumb::Refused), !fits);
    }

    /// 壊れた中身はどれでも答えを持ち、返る絵の画素は読めている。
    #[test]
    fn broken_files_answer(at in 0_usize..200, byte in any::<u8>()) {
        let inner = guest_file("jpeg");
        let mut data = wrapped(&inner, &inner);
        if let Some(held) = data.get_mut(at) {
            *held = byte;
        }
        if let Thumb::Made(picture) = thumbnail(&data, Size { width: 4096, height: 4096 }) {
            prop_assert!(picture.pixels.is_ok());
        }
    }
}
