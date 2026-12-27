use super::*;

/// 文脈 `context` と旗 `flags` の全ての値で、通る組は通る文脈と 0 から 6 の旗だけ。
#[kani::proof]
fn class_check() {
    let context: u32 = kani::any();
    let flags: u32 = kani::any();
    let answer = check(Terms { context, flags });
    if answer == Check::Accept {
        assert!(context <= 0x11 && flags < 7);
    }
    if answer == Check::Agile {
        assert!(context <= 0x11 && flags == AGILE);
    }
    if flags == 0x100 {
        assert!(answer == Check::Refuse);
    }
}

/// 止まった登録は見えず、CLSCTX_INPROC_SERVER を含む止まらない登録は見え、一度きりと複数回は両立しない。
#[kani::proof]
fn class_entry() {
    let context: u32 = kani::any();
    let flags: u32 = kani::any();
    let entry = Entry::new([0; 16], 0, Terms { context, flags });
    if flags & SUSPENDED != 0 {
        assert!(!entry.inproc);
    } else if context & INPROC != 0 {
        assert!(entry.inproc);
    }
    assert!(!(entry.single && flags & MULTIPLE_USE != 0));
}
