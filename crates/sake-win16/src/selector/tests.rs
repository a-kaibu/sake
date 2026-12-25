//! セレクターの表の試験。

use super::{Block, Descriptor, Full, NotHead, Selector, Selectors, Usage};
use core::num::NonZeroU32;

fn block(base: u32, length: u32) -> Block {
    let made = NonZeroU32::new(length).and_then(|length| Block::new(base, length, Usage::Data));
    made.unwrap_or_else(|| panic!("{base:#x} から {length:#x} バイトは番地の空間に収まる"))
}

fn data(base: u32, last: u32) -> Option<Descriptor> {
    Some(Descriptor { base, last, usage: Usage::Data })
}

#[test]
fn blocks_take_the_first_run_that_fits() {
    let mut table = Selectors::default();
    assert!((0..=u16::MAX).all(|value| table.find(value).is_none()));
    // 32 より小さい値は失敗の番号なので、最初のセレクターは 0x27。
    assert_eq!(table.place(block(0x1000, 0x10)).map(Selector::get), Ok(0x27));
    assert_eq!(table.place(block(0x2_0000, 0x2_0001)).map(Selector::get), Ok(0x2F));
    assert_eq!(table.place(block(0x9000, 0x1_0000)).map(Selector::get), Ok(0x47));
    assert_eq!(table.find(0x2F), data(0x2_0000, 0x2_0000));
    assert_eq!(table.find(0x37), data(0x3_0000, 0x1_0000));
    assert_eq!(table.find(0x3F), data(0x4_0000, 0));
    // 特権の要求は見ず、GDT を指す値は配ったものではない。
    assert_eq!((table.find(0x26), table.find(0x23)), (data(0x1000, 0xF), None));
    // 空いた一つには二つ続きは入らず、一つなら入る。
    assert_eq!(table.release(0x27), Ok(()));
    assert_eq!(table.place(block(0, 0x1_0001)).map(Selector::get), Ok(0x4F));
    assert_eq!(table.place(block(0, 1)).map(Selector::get), Ok(0x27));
}

#[test]
fn releasing_frees_one_block() {
    let mut table = Selectors::default();
    for base in [0x10_0000, 0x20_0000] {
        assert!(table.place(block(base, 0x1_8000)).is_ok());
    }
    // 続きのセレクターと、GDT を指す値では返せない。
    assert_eq!((table.release(0x2F), table.release(0x23)), (Err(NotHead), Err(NotHead)));
    assert_eq!(table.find(0x2F), data(0x11_0000, 0x7FFF));
    assert_eq!(table.release(0x27), Ok(()));
    assert_eq!((table.find(0x27), table.find(0x2F)), (None, None));
    assert_eq!((table.find(0x37), table.find(0x3F)), (data(0x20_0000, 0x1_7FFF), data(0x21_0000, 0x7FFF)));
    assert_eq!(table.release(0x27), Err(NotHead));
}

#[test]
fn a_full_table_refuses() {
    let mut table = Selectors::default();
    let placed = (0..0x2000).take_while(|_| table.place(block(0, 1)).is_ok()).count();
    assert_eq!(placed, 0x1FFC);
    assert_eq!(table.find(0xFFFF), data(0, 0));
    assert_eq!(table.place(block(0, 1)), Err(Full));
    assert_eq!(table.release(0xFFFF), Ok(()));
    assert_eq!((table.place(block(0, 0x1_0001)), table.find(0xFFFF)), (Err(Full), None));
    assert_eq!(table.place(block(0, 0x1_0000)).map(Selector::get), Ok(0xFFFF));
}

#[test]
fn replacing_keeps_the_first_selector() {
    let mut table = Selectors::default();
    for base in [0x10_0000, 0x20_0000, 0x30_0000] {
        assert!(table.place(block(base, 0x1_8000)).is_ok());
    }
    assert_eq!(table.release(0x37), Ok(()));
    // 縮めた残りは空き、頭は同じまま新しい番地を指す。
    assert_eq!(table.replace(0x27, block(0x40_0000, 0x1_0000)), Ok(Ok(())));
    assert_eq!((table.find(0x27), table.find(0x2F)), (data(0x40_0000, 0xFFFF), None));
    // 後ろの空きへ、次の塊の手前まで伸びる。
    assert_eq!(table.replace(0x27, block(0x50_0000, 0x4_0001)), Ok(Err(Full)));
    assert_eq!((table.find(0x27), table.find(0x2F)), (data(0x40_0000, 0xFFFF), None));
    assert_eq!(table.replace(0x27, block(0x50_0000, 0x4_0000)), Ok(Ok(())));
    assert_eq!((table.find(0x27), table.find(0x3F)), (data(0x50_0000, 0x3_FFFF), data(0x53_0000, 0xFFFF)));
    assert_eq!(table.find(0x47), data(0x30_0000, 0x1_7FFF));
    // 続きのセレクターと、配っていない値と、GDT を指す値は塊の頭ではない。
    for value in [0x2F, 0x57, 0x23] {
        assert_eq!(table.replace(value, block(0, 1)), Err(NotHead));
    }
    assert_eq!(table.release(0x27), Ok(()));
    assert_eq!((table.find(0x3F), table.find(0x47)), (None, data(0x30_0000, 0x1_7FFF)));
}
