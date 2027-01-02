//! 国と地域の関数の性質。Windows との照合は guest/region.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Located, get_geo_info_a, get_geo_info_w, get_user_geo_id};
use crate::codepage::CodePage;

const BUFFER: u32 = 0x1000;

proptest! {
    #[test]
    fn the_user_lives_where_the_system_speaks(japanese in any::<bool>()) {
        let mut memory = sake_ordered::BTreeMap::new();
        let mut named = false;
        let (code_page, nation) = if japanese { (CodePage::Japanese, 122) } else { (CodePage::Western, 244) };
        let answer = get_user_geo_id(Located { code_page, named: &mut named, guest: Guest::sole(&mut memory) }, (Number(16),));
        prop_assert_eq!(answer, Ok(Answer::new(nation)));
    }

    #[test]
    fn a_code_is_told_in_both_widths(room in 1_u32..8) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (BUFFER..BUFFER.saturating_add(16)).map(|at| (at, 0xCC)).collect();
        let mut named = false;
        let args = (Number(244), Number(5), Va::new(BUFFER), DataLength(room), Number(0));
        let wide = get_geo_info_w(Located { code_page: CodePage::Western, named: &mut named, guest: Guest::sole(&mut memory) }, args).unwrap();
        prop_assert_eq!(wide.value, if room >= 4 { 4 } else { 0 });
        let narrow = get_geo_info_a(Located { code_page: CodePage::Western, named: &mut named, guest: Guest::sole(&mut memory) }, args).unwrap();
        prop_assert_eq!(narrow.value, wide.value);
        let written: Vec<u8> = (BUFFER..).take(usize::try_from(room.min(4)).unwrap()).filter_map(|at| memory.get(&at).copied()).collect();
        prop_assert_eq!(written.as_slice(), &b"USA\0"[..written.len()]);
    }
}
