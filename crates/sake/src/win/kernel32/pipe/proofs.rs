//! パイプの番号の性質。Windows 実機との照合は guest/pipe.c の縦断試験。

use super::LinkKey;

/// どのパイプの番号も 0 でなく、別のパイプの番号と違う。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_file_numbers() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    assert_ne!(LinkKey(one).number(), 0);
    assert_eq!(LinkKey(one).number() == LinkKey(other).number(), one == other);
}
