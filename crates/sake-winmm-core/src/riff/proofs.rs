//! RIFF の塊の欄・探し方・塊の後の位置・親の終わり・大きさの性質。

use super::{Chunk, Find};

/// 任意の塊。
fn any_chunk() -> Chunk {
    Chunk::from(kani::any::<[u32; 5]>())
}

/// 塊の欄は 5 語の MMCKINFO の順。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_chunk_words() {
    let words: [u32; 5] = kani::any();
    let chunk = Chunk::from(words);
    assert_eq!((chunk.id, chunk.size, chunk.form), (words[0], words[1], words[2]));
    assert_eq!((chunk.offset, chunk.flags), (words[3], words[4]));
}

/// 旗は測った四つだけを受け、名前は ckid、種類は RIFF・LIST と fccType を共に比べる。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_find_accepts() {
    let (flags, wanted): (u32, Chunk) = (kani::any(), any_chunk());
    let (id, form): (u32, u32) = (kani::any(), kani::any());
    match Find::of(flags, wanted) {
        None => assert!(!matches!(flags, 0 | 0x10 | 0x20 | 0x40)),
        Some(find) => {
            let expected = match flags {
                0 => true,
                0x10 => id == wanted.id,
                0x20 => id == 0x4646_4952 && form == wanted.form,
                0x40 => id == 0x5453_494C && form == wanted.form,
                _ => panic!("測っていない旗を受けた"),
            };
            assert_eq!(find.accepts(&Chunk { id, form, ..wanted }), expected);
        }
    }
}

/// 塊の後の位置は、偶数に切り上げた大きさ (0xFFFFFFFF は 0) を足した 31 ビットの位置で、越えれば拒む。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_chunk_end() {
    let (offset, size): (u32, u32) = (kani::any(), kani::any());
    let rounded = if size == u32::MAX { 0 } else { u64::from(size) + u64::from(size % 2) };
    let end = u64::from(offset) + rounded;
    let chunk = Chunk { offset, size, ..any_chunk() };
    match chunk.end() {
        Some(got) => assert_eq!(u64::from(got), end),
        None => assert!(end > 0x7FFF_FFFF),
    }
    assert!(end > 0x7FFF_FFFF || chunk.end().is_some());
}

/// 中身が親の中身の終わり + 塊の頭 (8) 以後に始まる塊だけが親の外。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_beyond_parent() {
    let (offset, parent): (u32, Chunk) = (kani::any(), any_chunk());
    let end = u64::from(parent.offset) + u64::from(parent.size) + 8;
    assert_eq!(parent.excludes(offset), u64::from(offset) >= end);
}

/// 作った塊の大きさは中身の始まりからの数で、前なら無い。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_chunk_written() {
    let (position, chunk): (u32, Chunk) = (kani::any(), any_chunk());
    let (at, offset) = (position.cast_signed(), chunk.offset.cast_signed());
    match chunk.written(position) {
        Some(size) => assert_eq!(i64::from(size), i64::from(at) - i64::from(offset)),
        None => assert!(at < offset),
    }
}
