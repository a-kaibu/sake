//! 写す書式の大きさと、型の欄の番地の性質。Windows 実機との照合は guest/mediatype.c と guest/x64mediatype.c の縦断試験。

use sake_winapi::word::Word;

use super::copying::copied;
use super::shape::{HEAD, Type};

/// 任意の書式の欄で、写すのは大きさも番地もある書式だけ。欄は型の終わりの三つに、番地の幅の間隔で隙間なく並ぶ。
#[kani::proof]
#[kani::unwind(1)]
fn dmo_copied_format() {
    let (size, format): (u32, u32) = kani::any();
    let bytes = copied([size, format]);
    assert!(bytes == size || bytes == 0);
    assert_eq!(bytes != 0, size != 0 && format != 0);
    let at: u32 = kani::any();
    let width = if kani::any() { Word::Wide } else { Word::Narrow };
    let fields = Type { at, width }.fields();
    assert_eq!(fields.owner, at.wrapping_add(if width == Word::Wide { 64 } else { HEAD }));
    assert_eq!(fields.format_size, fields.owner.wrapping_add(width.size()));
    assert_eq!(fields.format, fields.format_size.wrapping_add(width.size()));
    assert_eq!(at.wrapping_add(fields.bytes), fields.format.wrapping_add(width.size()));
}
