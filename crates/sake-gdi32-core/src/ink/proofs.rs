use super::{Inked, rop2};

/// kikizake GDI.ROP2.TRUTH と GDI.ROP2.ZERO。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_rop2_bit() {
    let mode: u32 = kani::any();
    kani::assume(mode <= 16);
    let (pen, below): (u32, u32) = kani::any();
    let i = kani::any::<u32>() & 31;
    let bit = |v: u32| (v >> i) & 1;
    let index = (bit(pen) << 1) | bit(below);
    assert_eq!(bit(rop2(mode, Inked { pen, below })), (mode.wrapping_sub(1) >> index) & 1);
}
