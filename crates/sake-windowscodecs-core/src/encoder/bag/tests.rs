use proptest::prelude::*;
use sake_winapi::word::Word;

use super::layout::variant;
use super::*;
use crate::encoder::Container;
use crate::encoder::tests::{blank, lent};
use crate::object::Face;

const THIS: u32 = 0x400;
const OPTION: u32 = 0x1000;
const TEXT: u32 = 0x1100;
const VARIANTS: u32 = 0x1200;
const BACK: u32 = 0x1240;
const ERRORS: u32 = 0x1300;

proptest! {
    /// 幅ごとの並びで書いた VARIANT は、同じ並びで読み戻せる。
    #[test]
    fn written_values_are_read_back_from_memory(value in 0_u32..256, wide: bool) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let layout = Layout::of(word);
        let mut objects = Objects::default();
        objects.insert(Face::Options, THIS, Object::Options(Bag::new(Container::Jpeg)));
        let mut memory = blank(OPTION, 0x400);
        let text: Vec<u8> = "JpegYCrCbSubsampling\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut state = lent(&mut objects, &mut memory);
        state.guest.write(Va::new(TEXT), &text).ok();
        state.guest.write_words(Va::new(OPTION).wrapping_add(layout.name), &[TEXT]).ok();
        state.guest.write(Va::new(VARIANTS), &variant(layout, 17, value)).ok();
        state.word = word;
        let args = (ComObject(THIS), DataLength(1), Va::new(OPTION), Va::new(VARIANTS));
        let Ok(Step::Ask(Wanted::Notice(Notice::Option), next)) = Write::start(state, args) else { return Err(TestCaseError::fail("no notice")) };
        let mut state = lent(&mut objects, &mut memory);
        state.word = word;
        let done = Write::resume(state, next, Supplied::Done).ok();
        prop_assert!(matches!(done, Some(Step::Done(answer)) if answer == Answer::new(0)));
        let mut state = lent(&mut objects, &mut memory);
        state.word = word;
        let args = (ComObject(THIS), DataLength(1), Va::new(OPTION), Va::new(0), Va::new(BACK), Va::new(ERRORS));
        let Ok(Step::Ask(Wanted::Notice(Notice::Option), next)) = Read::start(state, args) else { return Err(TestCaseError::fail("no notice")) };
        let mut state = lent(&mut objects, &mut memory);
        state.word = word;
        let done = Read::resume(state, next, Supplied::Done).ok();
        prop_assert!(matches!(done, Some(Step::Done(answer)) if answer == Answer::new(0)));
        let head = lent(&mut objects, &mut memory).guest.words::<3>(Va::new(BACK)).ok();
        prop_assert_eq!(head, Some([17, 0, value]));
    }

    /// 数は入れ物の形式の性質の数。
    #[test]
    fn the_count_is_the_formats_number_of_properties(which in 0_usize..3) {
        let (container, number) = [(Container::Bmp, 1), (Container::Png, 2), (Container::Jpeg, 10)][which];
        let mut objects = Objects::default();
        objects.insert(Face::Options, THIS, Object::Options(Bag::new(container)));
        let mut memory = blank(OPTION, 4);
        let answer = count_properties(lent(&mut objects, &mut memory), (ComObject(THIS), Va::new(OPTION))).ok();
        prop_assert_eq!(answer, Some(Answer::new(0)));
        let got = lent(&mut objects, &mut memory).guest.words::<1>(Va::new(OPTION)).ok();
        prop_assert_eq!(got, Some([number]));
    }
}
