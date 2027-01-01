use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::{Family, MZ, PE, family, of_contents};

/// `at` に `signature` を持つ、長さ `len` の MZ のファイル。
fn image(len: usize, at: u8, signature: &[u8]) -> Vec<u8> {
    let mut file = vec![0; len];
    for (to, from) in file.iter_mut().zip(b"MZ") {
        *to = *from;
    }
    if let Some(place) = file.get_mut(0x3C) {
        *place = at;
    }
    for (to, from) in file.iter_mut().skip(usize::from(at)).zip(signature) {
        *to = *from;
    }
    file
}

proptest! {
    #[test]
    fn prop_the_family_follows_the_extension(stem in "[a-z]{1,8}", upper in any::<bool>()) {
        for (extension, expected) in [("exe", Family::Program), ("com", Family::Command), ("bat", Family::Batch), ("cmd", Family::Batch), ("scr", Family::Other), ("dll", Family::Other)] {
            let extension = if upper { extension.to_ascii_uppercase() } else { extension.to_owned() };
            let name = format!("d\\{stem}.{extension}");
            prop_assert_eq!(family(name.as_bytes()), expected);
        }
        prop_assert_eq!(family(stem.as_bytes()), Family::Other);
    }

    #[test]
    fn prop_any_contents_give_a_measured_answer(file in prop::collection::vec(any::<u8>(), 1..400)) {
        let (value, error) = of_contents(&file);
        prop_assert!([WinError::SUCCESS, WinError::ACCESS_DENIED].contains(&error));
        prop_assert!(value == 0 || value == MZ || [PE, 0x454E].contains(&(value & 0xFFFF)));
        prop_assert!(file.len() >= 64 || (value, error) == (0, WinError::ACCESS_DENIED));
    }

    #[test]
    fn prop_a_portable_header_is_read_whole_or_not_at_all(short in 4usize..0xF8) {
        let cut = image(0x80_usize.wrapping_add(short), 0x80, b"PE\0\0");
        prop_assert_eq!(of_contents(&cut), (MZ, WinError::ACCESS_DENIED));
        let whole = image(0x80 + 0xF8, 0x80, b"PE\0\0");
        prop_assert_eq!(of_contents(&whole), (PE, WinError::SUCCESS));
    }
}
