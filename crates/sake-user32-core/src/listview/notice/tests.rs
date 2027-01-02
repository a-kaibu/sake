use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Ask, Note, Sender, answered, image_answered, ask_bytes, bytes};
use crate::listview::rows::Row;

fn word(block: &[u8], index: usize) -> Option<u32> {
    block.as_chunks::<4>().0.get(index).map(|&four| u32::from_le_bytes(four))
}

proptest! {
    #[test]
    fn a_notice_starts_with_its_sender(hwnd: u32, id: u32, header: u32, item in 0u32..4, count in 0usize..4) {
        let rows = Row::blank(count);
        let list = Sender { hwnd, id, encoding: Encoding::Wide, rows: &rows };
        let heading = bytes(&list, Note::Heading { header, code: 1, item, width: 2 });
        prop_assert_eq!(heading.as_deref().and_then(|block| word(block, 0)), Some(header));
        let deleting = bytes(&list, Note::Deleting(item));
        prop_assert_eq!(deleting.is_some(), usize::try_from(item).is_ok_and(|at| at < count));
        if let Some(block) = deleting {
            prop_assert_eq!((word(&block, 0), word(&block, 1), word(&block, 3)), (Some(hwnd), Some(id), Some(item)));
        }
    }

    #[test]
    fn a_text_question_names_the_item_and_the_buffer(item in 0u32..4, buffer: u32, room: u32, encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)], text: bool, image: u32) {
        let rows = Row::blank(2);
        let list = Sender { hwnd: 1, id: 2, encoding, rows: &rows };
        let block = ask_bytes(&list, Ask { item, subitem: 0, buffer, room, text, image, number: 0 });
        prop_assert_eq!(block.is_some(), item < 2);
        if let Some(block) = block {
            prop_assert_eq!((word(&block, 4), word(&block, 8), word(&block, 9)), (Some(item), Some(buffer), Some(room)));
            prop_assert_eq!(word(&block, 3), Some(u32::from(text) | if image == 0 { 0 } else { 2 }));
        }
    }

    #[test]
    fn an_answer_is_read_from_its_own_word(text in 1u32.., keep: bool) {
        let mut block = vec![0u8; 40];
        let mask = if keep { 0x1001u32 } else { 1 };
        if let Some(at) = block.get_mut(12..16) {
            at.copy_from_slice(&mask.to_le_bytes());
        }
        if let Some(at) = block.get_mut(32..36) {
            at.copy_from_slice(&text.to_le_bytes());
        }
        prop_assert_eq!(answered(&block), (!keep).then_some(text));
        if let Some(at) = block.get_mut(40..44) {
            at.copy_from_slice(&text.to_le_bytes());
        }
        prop_assert_eq!(image_answered(&block), None);
        block.resize(44, 7);
        prop_assert_eq!(image_answered(&block), Some(0x0707_0707));
    }
}
