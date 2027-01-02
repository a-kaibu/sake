use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::image_nt_header;

/// 像の番地。
const IMAGE: Va = Va::new(0x1000);

proptest! {
    /// `MZ` と `PE\0\0` が揃えば見出しの番地、どちらかが欠ければ NULL。
    #[test]
    fn the_header_is_found_only_when_both_marks_are_there(offset in 0x40_u32..0x400, dos: bool, signature: bool) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0x1000..0x2000).map(|at| (at, 0)).collect();
        let mut guest = Guest::sole(&mut memory);
        if dos {
            guest.write(IMAGE, b"MZ").unwrap();
        }
        guest.write(IMAGE.wrapping_add(0x3C), &offset.to_le_bytes()).unwrap();
        if signature {
            guest.write(IMAGE.wrapping_add(offset), b"PE\0\0").unwrap();
        }
        let answer = image_nt_header(guest, (IMAGE,)).unwrap();
        if dos && signature {
            prop_assert_eq!((answer.value, answer.error), (IMAGE.wrapping_add(offset).get(), None));
        } else {
            prop_assert_eq!((answer.value, answer.error), (0, Some(WinError::BAD_EXE_FORMAT)));
        }
    }
}
