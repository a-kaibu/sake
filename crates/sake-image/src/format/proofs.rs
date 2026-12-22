//! 行の長さの Kani の証明。

use super::Format;

/// 一行のバイト数は、全ての画素のビットが入り、一つ少ないと入らない。
#[kani::proof]
#[kani::unwind(24)]
fn rows_hold_every_pixel() {
    let width: u32 = kani::any();
    for format in Format::ALL {
        let (bits, bytes) = (u128::from(width) * u128::from(format.bits()), u128::from(format.row_bytes(width)));
        assert!(bytes * 8 >= bits && (bytes == 0 || (bytes - 1) * 8 < bits));
    }
}
