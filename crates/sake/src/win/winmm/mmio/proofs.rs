//! RIFF の純粋な規則 (塊の欄・探し方・塊の後の位置・親の終わり・名前の詰め方・番号・手続きの頼み) の性質。Windows 実機との照合は
//! guest/mmiomem.c・guest/mmiofirst.c の縦断試験。

use super::chunk::{Chunk, Find, beyond_parent, chunk_end};
use super::procs::Request;
use super::{fourcc, issue, issued};

/// 任意の塊。
fn any_chunk() -> Chunk {
    Chunk::from_words(kani::any())
}

/// 塊の欄は 5 語の MMCKINFO の順。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_chunk_words() {
    let words: [u32; 5] = kani::any();
    let chunk = Chunk::from_words(words);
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
            assert_eq!(find.accepts(id, form), expected);
        }
    }
}

/// 塊の後の位置は、偶数に切り上げた大きさ (0xFFFFFFFF は 0) を足した 31 ビットの位置で、越えれば拒む。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_chunk_end() {
    let (offset, size): (u32, u32) = (kani::any(), kani::any());
    let rounded = if size == u32::MAX { 0 } else { u64::from(size) + u64::from(size % 2) };
    let end = u64::from(offset) + rounded;
    match chunk_end(offset, size) {
        Some(got) => assert_eq!(u64::from(got), end),
        None => assert!(end > 0x7FFF_FFFF),
    }
    assert!(end > 0x7FFF_FFFF || chunk_end(offset, size).is_some());
}

/// 中身が親の中身の終わり + 塊の頭 (8) 以後に始まる塊だけが親の外。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_beyond_parent() {
    let (offset, parent): (u32, Chunk) = (kani::any(), any_chunk());
    let end = u64::from(parent.offset) + u64::from(parent.size) + 8;
    assert_eq!(beyond_parent(offset, parent), u64::from(offset) >= end);
}

/// 渡す HMMIO は NULL にならず、前に渡したどれとも違う (次の番号は必ず増える)。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_handles() {
    let next: u32 = kani::any();
    match issue(next) {
        Some((handle, after)) => {
            assert!(handle != 0 && after > handle);
            assert!(next == 0 || handle == next);
            assert!(issue(after).is_none_or(|(second, _)| second > handle));
            assert!(!issued(handle, next) && !issued(0, after));
            // 番号は初めの番号から 2 ずつ増えるので、次の番号も奇数。
            assert!(next % 2 == 0 && next != 0 || issued(handle, after) || handle < 0xF001);
        }
        None => assert!(next >= 0xFFFF_FFFE),
    }
}

/// mmioInstallIOProc は一つの頼みの旗だけを受け、MMIO_GLOBALPROC は据えるときだけ付けられる。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_requests() {
    let flags: u32 = kani::any();
    let expected = match flags {
        0 => Some(Request::Nothing),
        0x1_0000 | 0x1001_0000 => Some(Request::Install),
        0x2_0000 => Some(Request::Remove),
        0x4_0000 => Some(Request::Find),
        _ => None,
    };
    assert!(Request::of(flags) == expected);
}

/// 5 文字までの名前: 先頭の 4 文字を小さい端に並べ、足りない所は空白、大文字にするのは ASCII の小文字だけ。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_fourcc_padding() {
    let bytes: [u8; 5] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let upper: bool = kani::any();
    let code = fourcc(&bytes[..len], upper).to_le_bytes();
    let at: usize = kani::any();
    kani::assume(at < 4);
    let expected = if at >= len {
        b' '
    } else if upper && bytes[at] >= b'a' && bytes[at] <= b'z' {
        bytes[at] - 32
    } else {
        bytes[at]
    };
    assert_eq!(code[at], expected);
}
