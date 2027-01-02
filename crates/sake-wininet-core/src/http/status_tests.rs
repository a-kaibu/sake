//! 知らせの中身の形の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::invoke::Argument;
use sake_winapi::word::Word;

use super::status::{Event, Status};
use super::{Entry, Handles, Node, Timeouts};

/// 手続きの番地。
const CALLBACK: u32 = 0x0040_1000;

fn told(handles: &mut Handles, text: Encoding, event: Event, word: Word) -> Option<Vec<Argument>> {
    let node = Node::Internet { agent: Vec::new(), asynchronous: false };
    let handle = handles.insert(Entry { parent: 0, timeouts: Timeouts::default(), context: 7, node }).ok()?;
    handles.set_callback(handle, Status { target: CALLBACK, text })?;
    handles.tell(handle, event);
    let notice = handles.take_notices().pop()?;
    Some(notice.call(word).args)
}

proptest! {
    #[test]
    fn a_notice_is_laid_out_for_the_program(name in "[a-z0-9./:]{0,30}", text in prop::sample::select(vec![Encoding::Ansi, Encoding::Wide]), count: u32) {
        let mut handles = Handles::default();
        let args = told(&mut handles, text, Event::Redirect(name.clone().into_bytes()), Word::Narrow).ok_or_else(|| TestCaseError::fail("知らせ"))?;
        let units = name.len().saturating_add(1);
        let bytes = text.pick(units, units.saturating_mul(2));
        let counted = text.pick(units, name.len());
        prop_assert_eq!(args.get(2), Some(&Argument::Value(110)));
        prop_assert!(matches!(args.get(3), Some(Argument::Block(block)) if block.len() == bytes));
        prop_assert_eq!(args.get(4), Some(&Argument::Value(u32::try_from(counted).map_err(|_| TestCaseError::fail("長さ"))?)));
        let sent = told(&mut handles, text, Event::Sent(count), Word::Narrow).ok_or_else(|| TestCaseError::fail("知らせ"))?;
        prop_assert_eq!(sent.get(3), Some(&Argument::Block(count.to_le_bytes().to_vec())));
    }

    #[test]
    fn events_are_told_to_handles_with_a_context(text in prop::sample::select(vec![Encoding::Ansi, Encoding::Wide]), context: u64) {
        let mut handles = Handles::default();
        let node = Node::Internet { agent: Vec::new(), asynchronous: false };
        let watched = handles.insert(Entry { parent: 0, timeouts: Timeouts::default(), context, node }).map_err(|_| TestCaseError::fail("ハンドル"))?;
        handles.set_callback(watched, Status { target: CALLBACK, text }).ok_or_else(|| TestCaseError::fail("手続き"))?;
        handles.tell(watched, Event::Sending);
        prop_assert_eq!(handles.take_notices().len(), usize::from(context != 0));
        for (word, size) in [(Word::Narrow, 4), (Word::Wide, 8)] {
            let args = told(&mut handles, text, Event::Created(12), word).ok_or_else(|| TestCaseError::fail("知らせ"))?;
            prop_assert_eq!(args.get(1), Some(&Argument::LongPtr(7)));
            prop_assert!(matches!(args.get(3), Some(Argument::Block(block)) if block.len() == size));
        }
        for (word, length) in [(Word::Narrow, 8), (Word::Wide, 16)] {
            let args = told(&mut handles, text, Event::Completed { result: 1, error: 997 }, word).ok_or_else(|| TestCaseError::fail("知らせ"))?;
            prop_assert!(matches!(args.get(3), Some(Argument::Block(block)) if block.len() == length && block.iter().skip(length / 2).take(4).eq(&997u32.to_le_bytes())));
        }
        let closing = told(&mut handles, text, Event::Closed, Word::Narrow).ok_or_else(|| TestCaseError::fail("知らせ"))?;
        prop_assert_eq!(closing.get(3), Some(&Argument::Value(0)));
        prop_assert_eq!(closing.get(4), Some(&Argument::Value(0)));
    }
}
