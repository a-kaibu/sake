//! 8.3 の名前の調べを、偽の触る所で呼ぶ。Windows 実機との照合は guest/localeids.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::check_name_legal_w;
use crate::directories::Directories;
use crate::volume::Kind;
use crate::volume::tests::{NAME, OUT, World};

proptest! {
    #[test]
    fn a_short_name_fits_the_buffer(stem in "[A-Z]{1,8}", extension in "[A-Z]{0,3}", size in 0_u32..16) {
        let name = if extension.is_empty() { stem } else { format!("{stem}.{extension}") };
        let mut world = World::new(&name, Ok(Kind::File));
        let legal = Va::new(OUT.saturating_add(64));
        let answer = check_name_legal_w(&mut world, (Va::new(NAME), Va::new(OUT), DataLength(size), Va::new(0), legal));
        if usize::try_from(size).unwrap() > name.len() {
            prop_assert_eq!(answer, Ok(Answer::new(1)));
            prop_assert_eq!(world.guest().read::<4>(legal).map(u32::from_le_bytes), Ok(1));
        } else {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        }
    }
}
