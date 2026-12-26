//! BMP の読み方の試験。

use proptest::strategy::Strategy;
use crate::file::tests::matched;
use crate::file::{Fault, File, Unread, cut_bmp};

#[test]
fn bitmaps_match_the_measured_rules() {
    assert_eq!(matched(&["bmp-", "bmpfields", "bmppal", "bmpshort"]), 71);
}

#[test]
fn broken_bitmaps_answer_as_windows() {
    assert_eq!(matched(&["broken-bmp", "broken-big-bmp", "garbage"]), 9);
}

#[test]
fn run_lengths_match_the_measured_rules() {
    assert_eq!(matched(&["bmprle"]), 18);
}

/// 幅 3、高さ `height` の 24 ビットの BMP。画素は位置で決まる。
fn small(height: i32) -> Vec<u8> {
    let mut file = b"BM".to_vec();
    for word in [0_u32, 0, 54, 40, 3, height.cast_unsigned()] {
        file.extend_from_slice(&word.to_le_bytes());
    }
    file.extend_from_slice(&[1, 0, 24, 0]);
    file.extend_from_slice(&[0; 24]);
    file.extend((0..48_u8).take(usize::try_from(height.unsigned_abs()).unwrap().saturating_mul(12)));
    file
}

#[test]
fn a_bitmap_head_tells_what_the_whole_file_tells() {
    for height in [4, -4] {
        let data = small(height);
        let length = u64::try_from(data.len()).unwrap();
        let whole = File::read(&data).unwrap();
        let head = File::head_of_bmp(&data[..54], length).unwrap();
        let (one, other) = (&head.pictures[0], &whole.pictures[0]);
        assert_eq!((one.size, one.format, one.resolution, &one.palette, one.reads), (other.size, other.format, other.resolution, &other.palette, other.reads));
        assert_eq!(File::head_of_bmp(&data[..54], length.saturating_sub(1)), Err(Unread::Fault(Fault::Pixels)));
    }
}

#[test]
fn rows_of_a_bitmap_make_a_picture_of_those_rows() {
    for height in [4, -4] {
        let data = small(height);
        let whole = File::read(&data).unwrap().pictures.remove(0);
        let lines: Vec<&[u8]> = (1..3_usize)
            .map(|y| {
                let line = if height > 0 { 3_usize.saturating_sub(y) } else { y };
                &data[54_usize.saturating_add(line.saturating_mul(12))..][..9]
            })
            .collect();
        let cut = cut_bmp(&data[..54], &lines).unwrap();
        assert_eq!(cut.size.height, 2);
        let (cut, whole) = (cut.pixels.unwrap(), whole.pixels.unwrap());
        assert_eq!((cut.row(0), cut.row(1)), (whole.row(1), whole.row(2)));
    }
}

proptest::proptest! {
    /// 見出しだけの読みは、画素がどこまであっても同じ大きさを答え、足りない長さは画素の誤り。
    #[test]
    fn bitmap_heads_do_not_depend_on_the_pixels(height in (1_i32..5).prop_flat_map(|height| proptest::sample::select(vec![height, height.saturating_neg()])), short in 1_u64..48) {
        let data = small(height);
        let length = u64::try_from(data.len()).unwrap();
        let head = File::head_of_bmp(&data[..54], length).unwrap();
        proptest::prop_assert_eq!(&head.pictures[0].size, &File::read(&data).unwrap().pictures[0].size);
        let cut = short.min(u64::from(height.unsigned_abs()).saturating_mul(12));
        proptest::prop_assert_eq!(File::head_of_bmp(&data[..54], length.saturating_sub(cut)), Err(Unread::Fault(Fault::Pixels)));
    }
}
