use super::super::{Inside, IMAGE};
use super::*;

/// 通り過ぎた塊は、読む所を覚えて次の絵に渡す。
#[test]
fn passed_blocks_are_remembered() {
    let mut seen = Seen::new();
    seen.control(None);
    seen.enter();
    seen.label(0xfe);
    seen.measured(2, 5);
    seen.passed(Inside::Skip { next: 0 }, 40);
    seen.enter();
    seen.label(0xff);
    seen.measured(2, 4);
    seen.passed(Inside::Skip { next: 0 }, 50);
    seen.enter();
    seen.label(0xff);
    seen.named(Some(b"XMP DataXMP"));
    seen.measured(2, 11);
    seen.passed(Inside::Skip { next: 0 }, 52);
    seen.enter();
    seen.label(0x77);
    seen.passed(Inside::Skip { next: 0 }, 55);
    let blocks = seen.shot(60);
    let lens: Vec<u32> = match blocks.get(1) {
        Some(Listed::Pending { parts, .. }) => parts.iter().map(|part| part.len).collect(),
        other => panic!("{other:?}"),
    };
    assert_eq!(lens, [2, 1, 5]);
    assert_eq!((blocks.len(), blocks.first(), blocks.get(2), blocks.get(3)), (5, Some(&Listed::Unread), Some(&Listed::Unread), Some(&Listed::Unread)));
    assert!(matches!(blocks.last(), Some(Listed::Pending { label: IMAGE, at: 60, .. })));
    assert_eq!(seen.shot(70).len(), 1);
}
