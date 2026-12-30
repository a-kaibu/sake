//! 写す書式の大きさの性質。Windows 実機との照合は guest/mediatype.c の縦断試験。

use super::copying::copied;
use super::{FORMAT, FORMAT_SIZE, OWNER, TYPE_SIZE};

/// 任意の書式の欄で、写すのは大きさも番地もある書式だけ。欄は型の終わりの三語に隙間なく並ぶ。
#[kani::proof]
#[kani::unwind(1)]
fn dmo_copied_format() {
    let (size, format): (u32, u32) = kani::any();
    let bytes = copied([size, format]);
    assert!(bytes == size || bytes == 0);
    assert_eq!(bytes != 0, size != 0 && format != 0);
    assert_eq!(OWNER + 4, FORMAT_SIZE);
    assert_eq!(FORMAT_SIZE + 4, FORMAT);
    assert_eq!(FORMAT + 4, TYPE_SIZE);
}
