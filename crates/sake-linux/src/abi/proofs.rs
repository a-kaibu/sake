//! 番地の上のバイトの除き方と、旗の読み替えの性質。

use super::Abi;

/// カーネルの untagged_addr (ビット 55 から符号を広げた値との論理積) と、任意の番地で同じ答え。
#[kani::proof]
#[kani::unwind(1)]
fn linux_untagged_addresses() {
    let at: u64 = kani::any();
    let extended = at.wrapping_shl(8).cast_signed().wrapping_shr(8).cast_unsigned();
    assert_eq!(Abi::Arm64.untagged(at), at & extended);
    assert_eq!(Abi::I386.untagged(at), at);
    assert_eq!(Abi::X64.untagged(at), at);
}

/// 旗の読み替えは、もう一度行うと元に戻り、動かす四つの旗の他は変えない。
#[kani::proof]
#[kani::unwind(3)]
fn linux_open_flags() {
    let flags: u32 = kani::any();
    let read = Abi::Arm64.open_flags(flags);
    assert_eq!(Abi::Arm64.open_flags(read), flags);
    for (own, common) in [(0o40_000, 0o200_000), (0o100_000, 0o400_000)] {
        assert_eq!((flags & own != 0, flags & common != 0), (read & common != 0, read & own != 0));
    }
    assert_eq!((flags ^ read) & !0o740_000, 0);
}
