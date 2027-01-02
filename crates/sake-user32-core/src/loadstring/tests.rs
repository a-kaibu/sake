//! 文字列の資源の写しの性質。

use sake_winapi::encoding::Letters;
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Hinstance, Number, Ansi, Wide};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::{LoadString, View};
use crate::testing::{guest_of, memory_at};

const BUFFER: u32 = 0x3_0000;

/// `room` の受け取り先へ `text` を写して、答えの値と先頭の 16 バイトを返す。
fn load<L: Letters>(text: &[u16], room: u32) -> Option<(u32, [u8; 16])> {
    let mut memory = memory_at(BUFFER, &[]);
    let args = (Hinstance(0), Number(1), Va::new(BUFFER), DataLength(room));
    let Ok(Step::Ask(_, next)) = LoadString::<L>::start(View { code_page: CodePage::Western, guest: guest_of(&mut memory) }, args) else { return None };
    let view = View { code_page: CodePage::Western, guest: guest_of(&mut memory) };
    let Ok(Step::Done(answer)) = LoadString::<L>::resume(view, next, Some(text.to_vec())) else { return None };
    let written = guest_of(&mut memory).read::<16>(Va::new(BUFFER)).ok()?;
    Some((answer.value, written))
}

proptest! {
    #[test]
    fn a_string_is_copied_to_the_room(text in proptest::collection::vec(0x20_u16..0x7F, 0..6), room in 1_u32..8) {
        let kept = text.len().min(usize::try_from(room).expect("小さい").saturating_sub(1));
        let (count, written) = load::<Ansi>(&text, room).expect("答える");
        prop_assert_eq!(usize::try_from(count).expect("小さい"), kept);
        for (at, unit) in text.iter().take(kept).enumerate() {
            prop_assert_eq!(written.get(at).map(|byte| u16::from(*byte)), Some(*unit));
        }
        prop_assert_eq!(written.get(kept), Some(&0));
    }

    #[test]
    fn a_wide_string_is_cut_to_the_room(text in proptest::collection::vec(any::<u16>(), 0..6), room in 1_u32..8) {
        let kept = text.len().min(usize::try_from(room).expect("小さい").saturating_sub(1));
        let (count, written) = load::<Wide>(&text, room).expect("答える");
        prop_assert_eq!(usize::try_from(count).expect("小さい"), kept);
        let expected: Vec<u8> = text.iter().take(kept).chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
        prop_assert_eq!(written.get(..expected.len()), Some(expected.as_slice()));
    }
}
