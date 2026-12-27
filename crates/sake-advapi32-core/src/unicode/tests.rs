use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;

const TEXT: u32 = 0x1000;
const RESULT: u32 = 0x4000;

fn process() -> ProcessId {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0
}

fn holding(text: &[u8], asked: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (TEXT..).zip(text.iter().copied()).collect();
    for (at, byte) in (RESULT..).zip(asked.to_le_bytes()) {
        memory.insert(at, byte);
    }
    memory
}

fn ask(memory: &mut BTreeMap<u32, u8>, code_page: CodePage, size: u32, result: u32) -> Answer {
    let reader = Reader { guest: Guest::new(memory, process()), code_page };
    is_text_unicode(reader, (Va::new(TEXT), Number(size), Va::new(result))).unwrap()
}

fn reported(memory: &mut BTreeMap<u32, u8>) -> u32 {
    u32::from_le_bytes(Guest::new(memory, process()).read(Va::new(RESULT)).unwrap())
}

fn pages() -> impl Strategy<Value = CodePage> {
    prop_oneof![Just(CodePage::Japanese), Just(CodePage::Western)]
}

proptest! {
    #[test]
    fn a_text_shorter_than_a_word_is_not_read(size in 0_u32..2, asked: u32, page in pages()) {
        let mut memory = holding(&[], asked);
        prop_assert_eq!(ask(&mut memory, page, size, RESULT), Answer::new(0));
        prop_assert_eq!(reported(&mut memory), ASCII16 | CONTROLS);
    }

    #[test]
    fn only_the_first_words_are_examined(text in prop::collection::vec(1_u8..=255, 514..600)) {
        let size = u32::try_from(text.len()).unwrap() & !1;
        let mut memory = holding(&text, 0);
        let mut guest = Guest::new(&mut memory, process());
        prop_assert_eq!(words(&mut guest, Va::new(TEXT), size).unwrap().len(), 256);
    }

    #[test]
    fn more_lead_bytes_never_weigh_more(size in 0_u32..2000, leads in 1_u32..600) {
        prop_assert_eq!(weight(size, 0), 3);
        prop_assert!(weight(size, leads.saturating_add(1)) <= weight(size, leads));
    }

    #[test]
    fn only_the_asked_tests_are_reported(text in prop::collection::vec(1_u8..=255, 4..64), asked: u32, page in pages()) {
        let mut memory = holding(&text, asked);
        ask(&mut memory, page, u32::try_from(text.len()).unwrap(), RESULT);
        prop_assert_eq!(reported(&mut memory) & !asked, 0);
    }

    #[test]
    fn the_answer_follows_the_reported_flags(text in prop::collection::vec(1_u8..=255, 4..64), asked: u32, page in pages()) {
        let size = u32::try_from(text.len()).unwrap();
        let mut memory = holding(&text, asked);
        let answer = ask(&mut memory, page, size, RESULT);
        let flags = reported(&mut memory);
        prop_assert_eq!(answer, Answer::new(u32::from(flags & 0x0FF0 == 0 && flags & 0xF00F != 0)));
    }
}
