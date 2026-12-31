use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::invoke::Returned;

use super::*;
use crate::decoder::state::{Scanned, Tap};
use crate::incoming::gif::Found;
use crate::incoming::gif::animation::Animation;
use crate::object::Face;
use crate::testing::{decoding, guest};

const THIS: u32 = 0x1000;

/// 塊を `blocks` まで通り過ぎた、ゲームの流れのデコーダー。
fn lent(tap: Tap, blocks: Vec<Listed>) -> Objects {
    let found = Found { screen: Vec::new(), control: None, descriptor: [0; 9], local: Vec::new(), code: 2, at: 0, from: 0, window: Vec::new(), blocks: blocks.into() };
    let mut decoder = decoding();
    decoder.tap = tap;
    decoder.scanned = Scanned::Upto(1);
    decoder.animation = Some(Animation::new(found));
    let mut objects = Objects::default();
    objects.insert(Face::Decoder, THIS, Object::Decoder(Box::new(decoder)));
    objects
}

fn comment() -> Listed {
    Listed::Pending { label: 0xfe, at: 40, parts: vec![Extent { at: 0, len: 2 }] }
}

/// 読んでいる塊。
fn reading(stage: Stage, waiting: Waiting) -> Fetch {
    Fetch { stream: 1, owner: THIS, index: 0, at: 40, label: 0xfe, parts: vec![Extent { at: 0, len: 2 }], next: 0, saved: 0, stage, raw: Vec::new(), waiting }
}

#[test]
fn only_pending_blocks_are_fetched() {
    let mut memory = BTreeMap::new();
    let objects = lent(Tap::Guest(1), vec![comment(), Listed::Control([0; 4])]);
    assert!(matches!(start(&objects, (&mut guest(&mut memory), sake_winapi::word::Word::Narrow), THIS, 1), Err(Halt::Refused(_))));
    assert!(matches!(start(&objects, (&mut guest(&mut memory), sake_winapi::word::Word::Narrow), THIS, 2), Err(Halt::Refused(_))));
    let inner = lent(Tap::Inner(0), vec![comment()]);
    assert!(matches!(start(&inner, (&mut guest(&mut memory), sake_winapi::word::Word::Narrow), THIS, 0), Err(Halt::Refused(_))));
}

#[test]
fn a_fetched_block_is_remembered() {
    let mut objects = lent(Tap::Guest(1), vec![comment()]);
    let mut fetch = reading(Stage::Back, Waiting::Plain);
    fetch.raw = vec![0x21, 0xfe];
    stored(&mut objects, fetch).unwrap();
    let Some(Object::Decoder(decoder)) = objects.kind_ref(THIS) else { panic!("デコーダーが無い") };
    let block = decoder.animation.as_ref().and_then(|animation| animation.part(0));
    assert_eq!(block, Some(&Listed::Extension { label: 0xfe, raw: vec![0x21, 0xfe] }));
}

proptest! {
    #[test]
    fn failures_stop(code in 0x8000_0000_u32..) {
        let mut memory = BTreeMap::new();
        let mut objects = lent(Tap::Guest(1), vec![comment()]);
        let returned = Delivered::Returned(Returned { value: code, blocks: Vec::new() });
        let failed = resume(&mut objects, (&mut guest(&mut memory), sake_winapi::word::Word::Narrow), Fetching::Called(Box::new(reading(Stage::Seek, Waiting::Plain))), returned);
        prop_assert!(matches!(failed, Err(Halt::Refused(_))));
        let short = resume(&mut objects, (&mut guest(&mut memory), sake_winapi::word::Word::Narrow), Fetching::Taken(Box::new(reading(Stage::Read, Waiting::Plain)), 0), Delivered::Taken(vec![0x21]));
        prop_assert!(matches!(short, Err(Halt::Refused(_))));
    }
}
