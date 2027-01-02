//! 形式の名前の W 版の性質。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{fitted_wide_name, format_name_w};
use crate::atoms::Atoms;
use crate::clipask::NameView;
use crate::testing::{guest_of, memory_at};

proptest! {
    /// 名前は入れ物の字の数より一つ少ないまで写し、0 で終える。
    #[test]
    fn a_wide_name_is_cut_to_the_buffer(name in "[a-z]{1,8}", room in 0..12u32) {
        let cut: Option<Vec<u8>> = (room >= 2).then(|| name.encode_utf16().take(usize::try_from(room).unwrap_or(0).saturating_sub(1)).chain([0]).flat_map(u16::to_le_bytes).collect());
        prop_assert_eq!(fitted_wide_name(name.as_bytes(), room), cut);
    }

    /// 登録していない番号は書かずに断る。
    #[test]
    fn a_wide_name_is_answered_by_format(format in 0..0xFFFFu32, size in any::<u32>()) {
        let atoms = Atoms::default();
        let mut memory = memory_at(0x100, &[0]);
        let view = NameView { atoms: &atoms, guest: guest_of(&mut memory) };
        let want = if format < 0xC000 { WinError::INVALID_PARAMETER } else { WinError::INVALID_HANDLE };
        let answer = format_name_w(view, (Number(format), Va::new(0x100), Number(size)));
        prop_assert!(matches!(answer, Ok(answer) if answer.value == 0 && answer.error == Some(want)));
    }
}
