//! DC の無い表での答えと、面の置き換えの札。

use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_font::ttf::{Reader, tables_at};
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Flags, Hdc, Number, Offset};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Answer, Lettered, get_font_data, get_font_unicode_ranges, get_glyph_indices_w, get_kerning_pairs, get_text_charset, get_text_charset_info, get_text_face_w, reshaped, script_tags};
use crate::lettering::tests::Bare;
use crate::testing::Placed;

/// DC の無い表を借りた答え。
fn asked(live: u32, call: impl FnOnce(Lettered<'_>) -> Result<Answer, Halt>) -> Option<u32> {
    let (mut fonts, mut memory) = (Bare(live), Placed::default());
    call(Lettered { fonts: &mut fonts, guest: Guest::sole(&mut memory), code_page: CodePage::Western }).ok().map(|answer| answer.value)
}

proptest! {
    /// DC でないハンドルは、書かずに関数ごとの失敗の値を答える。
    #[test]
    fn the_table_functions_answer_without_a_dc(live in 1u32..) {
        let dc = Hdc(live);
        prop_assert_eq!(asked(live, |lent| get_font_data(lent, (dc, Number(0), Offset(0), Va::new(0), DataLength(0)))), Some(u32::MAX));
        prop_assert_eq!(asked(live, |lent| get_font_unicode_ranges(lent, (dc, Va::new(0)))), Some(0));
        prop_assert_eq!(asked(live, |lent| get_glyph_indices_w(lent, (dc, Va::new(4), DataLength(1), Va::new(8), Flags(0)))), Some(u32::MAX));
        prop_assert_eq!(asked(live, |lent| get_kerning_pairs(lent, (dc, DataLength(0), Va::new(0)))), Some(0));
        prop_assert_eq!(asked(live, |lent| get_text_charset(lent, (dc,))), Some(1));
        prop_assert_eq!(asked(live, |lent| get_text_charset_info(lent, (dc, Va::new(0), Flags(0)))), Some(1));
        prop_assert_eq!(asked(live, |lent| get_text_face_w(lent, (dc, DataLength(0), Va::new(0)))), Some(0));
        prop_assert!(reshaped(&Bare(live), live).is_err());
    }
}

/// 三つのゴシックの面の GSUB の札は漢字・かな・ラテンの三つで、メイリオはギリシャとキリルも持つこと。途中で切れた表は読めた札だけ。
#[test]
fn the_gothic_faces_reshape_three_scripts() {
    let tags = |name: &str, end: usize| {
        let bytes = sake_testkit::machine_font(name).unwrap();
        let file = FontFile::parse(&bytes).unwrap();
        let table = tables_at(&bytes, file.faces[0].directory).unwrap().get(*b"GSUB").unwrap().bytes;
        script_tags(&Reader { bytes: table.get(..end).unwrap_or(table) }).into_iter().map(u32::to_be_bytes).collect::<Vec<_>>()
    };
    assert_eq!(tags("msgothic.ttc", usize::MAX), [*b"hani", *b"kana", *b"latn"]);
    assert_eq!(tags("msgothic.ttc", 20), [*b"hani"]);
    assert_eq!(tags("msgothic.ttc", 5), [[0u8; 4]; 0]);
    assert_eq!(tags("meiryo.ttc", usize::MAX), [*b"cyrl", *b"grek", *b"hani", *b"kana", *b"latn"]);
}
