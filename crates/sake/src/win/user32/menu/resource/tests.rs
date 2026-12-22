use super::build;
use crate::end::{End, Unsupported};
use crate::win::cases::{Case, User32Case};
use crate::win::user32::menu::Menus;

/// 古い形と拡張の形の雛形を、どのバイトで切っても、壊れた雛形として断る (終わりの後を読まない)。切らなければメニューになる。
#[test]
fn a_cut_template_is_refused() {
    let old: [u16; 12] = [0, 0, 0, 5, 0x61, 0, 0x90, 0x62, 0, 0x80, 6, 0];
    let extended: [u16; 26] = [1, 4, 0, 0, 0, 0, 0, 0, 7, 0, 0x81, 0x61, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0x80, 0, 0, 0];
    for (words, used) in [(&old[..], 24usize), (&extended[..], 48)] {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        for cut in 0..used {
            let got = build(&mut Menus::default(), "LoadMenuIndirectA", 0, bytes.get(..cut).unwrap_or_default());
            assert_eq!(got, Err(End::Unsupported(Unsupported::Api { api: "LoadMenuIndirectA", case: Case::User32(User32Case::BrokenMenuResource) })), "{cut}");
        }
        assert!(matches!(build(&mut Menus::default(), "LoadMenuIndirectA", 0, &bytes), Ok(Some(_))));
    }
}
