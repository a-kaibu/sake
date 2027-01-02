//! 名前の切り詰めと、入れ物の大きさ。

use proptest::prelude::*;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};

use super::{resolve_locale_name, resolved};
use crate::codepage::CodePage;
use crate::locale::Accepted;
use crate::locale::calls::Localed;
use crate::testing::Bytes;

proptest! {
    /// 後ろの部分を落として探す。言語・文字・国の形は言語・国も探し、見つからなければ空。
    #[test]
    fn a_name_resolves_by_dropping_parts(suffix in "(-[a-z]{1,8}){0,3}") {
        prop_assert_eq!(resolved(&format!("ja-JP{suffix}")), "ja-JP");
        prop_assert_eq!(resolved("EN-latn-gb"), "en-GB");
        prop_assert_eq!(resolved("zh-Hant"), "zh-HK");
        prop_assert_eq!(resolved(&format!("xx{suffix}")), "");
    }

    /// 収まれば全部、足りなければ入る分と 0 を書く。
    #[test]
    fn the_buffer_takes_what_fits(room in 1_u32..10) {
        let mut memory = Bytes::default();
        let (name, out) = (Va::new(0x1000), Va::new(0x2000));
        let text: Vec<u8> = "fr-CA\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        Guest::sole(&mut memory).write(name, &text)?;
        let mut accepted = Accepted::default();
        let state = Localed { code_page: CodePage::Western, own: None, accepted: &mut accepted, guest: Guest::sole(&mut memory) };
        let answer = resolve_locale_name(state, (name, out, DataLength(room)))?;
        prop_assert_eq!(answer.value, if room >= 6 { 6 } else { 0 });
        let last = Guest::sole(&mut memory).read::<2>(Va::new(0x2000_u32.saturating_add(room.min(6).saturating_sub(1).saturating_mul(2))))?;
        prop_assert_eq!(last, [0, 0]);
    }
}
