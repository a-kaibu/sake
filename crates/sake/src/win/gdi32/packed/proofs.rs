//! 詰めた DIB の見出しの読み方と連長符号の展開の、全ての値についての性質。画素の読み方と Windows 実機との照合は
//! guest/loadbitmap.c の縦断試験。

use super::{Coding, Header, expand_rle, header_of};

/// 見出しの大きさ 40 と 12 だけを読み、読めるなら planes 1・正の大きさで、画素は色表の後に置く。上から下と答えるのは高さが負のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn packed_header_rules() {
    let head: [u8; 52] = kani::any();
    let size = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let negative = i32::from_le_bytes([head[8], head[9], head[10], head[11]]) < 0;
    let layout = match header_of(&head) {
        Header::Layout(layout) => {
            assert!(size == 12 || !negative);
            layout
        }
        Header::TopDown(layout) => {
            assert!(size == 40 && negative);
            layout
        }
        Header::Unmeasured(_) => return,
    };
    assert!(size == 40 || size == 12);
    assert!(layout.width > 0 && layout.height > 0);
    assert!(u64::from(layout.width) * u64::from(layout.height) <= 1 << 24);
    assert!(layout.palette_len <= 256);
    assert!(layout.entry == if size == 12 { 3 } else { 4 });
    assert_eq!(layout.bits_at, layout.palette_at + layout.palette_len * layout.entry);
    let planes = if size == 12 { u16::from_le_bytes([head[8], head[9]]) } else { u16::from_le_bytes([head[12], head[13]]) };
    assert_eq!(planes, 1);
    if matches!(layout.coding, Coding::Rle8 | Coding::Rle4) {
        assert!(size == 40 && layout.bits_len == u32::from_le_bytes([head[20], head[21], head[22], head[23]]) && layout.bits_len != 0);
    }
    if matches!(layout.coding, Coding::Indexed(_) | Coding::Rle8 | Coding::Rle4) {
        assert!(layout.palette_len > 0);
    } else {
        assert_eq!(layout.palette_len, 0);
    }
}

/// 連長符号は画像の外を書かず、連続は値を、終わりの符号は何も書かない。
#[kani::proof]
#[kani::unwind(5)]
fn packed_rle_rules() {
    let code: [u8; 6] = kani::any();
    let nibbles: bool = kani::any();
    let mut indexes = [None; 6];
    expand_rle(&code, nibbles, 3, 2, &mut indexes);
    // どの画素かは任意の一つの番号で言う (六つを順に見る繰り返しは、符号の繰り返しの展開まで広げる)。
    let written = indexes[kani::any_where::<usize, _>(|&at| at < 6)];
    if code[0] == 0 && code[1] == 1 {
        assert!(written.is_none());
    }
    if code[0] > 0 {
        let first = if nibbles { code[1] >> 4 } else { code[1] };
        assert_eq!(indexes[0], Some(first));
    }
    if !nibbles {
        let [a, b, c, d, e, f] = code;
        assert!(written.is_none_or(|value| value == a || value == b || value == c || value == d || value == e || value == f));
    }
}
