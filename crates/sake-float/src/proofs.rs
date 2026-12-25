//! 旗の合わせ方と符号の操作の証明。

use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::Mode;

use super::{Floats, Raised};

/// 任意の旗。
fn any_raised() -> Raised {
    let sse = Raised::sse(Exceptions::from_bits(kani::any()));
    sse.with(Raised::x87(Exceptions::from_bits(kani::any())))
}

/// 合わせた旗はどちらかに在る旗だけで、順によらない。
#[kani::proof]
#[kani::unwind(3)]
fn float_raised_joins() {
    let (a, b) = (any_raised(), any_raised());
    let ((sse_a, x87_a), (sse_b, x87_b), (sse, x87)) = (a.registers(), b.registers(), a.with(b).registers());
    assert_eq!(sse.bits(), sse_a.bits() | sse_b.bits());
    assert_eq!(x87, x87_a | x87_b);
    assert_eq!(a.with(b), b.with(a));
    assert_eq!(a.with(b).popped(), 0);
}

/// 符号の操作は符号のビットだけに触れ、値の写しは旗だけを足す。
#[kani::proof]
#[kani::unwind(1)]
fn float_signs() {
    let floats = Floats::new(Mode::NEAREST, 0x027F);
    let (bits, negative): (u32, bool) = (kani::any(), kani::any());
    let value = floats.single(bits);
    assert_eq!(value.bits(), bits);
    assert_eq!(floats.zero().like(bits).bits(), bits);
    assert_eq!(value.abs().bits(), bits & 0x7FFF_FFFF);
    assert_eq!(value.negative(), bits >> 31 == 1);
    let turned = value.negated_if(negative);
    assert_eq!(turned.bits() ^ bits, if negative { 0x8000_0000 } else { 0 });
    assert_eq!(turned.negated_if(negative).bits(), bits);
    assert_eq!(value.after(any_raised()).bits(), bits);
}
