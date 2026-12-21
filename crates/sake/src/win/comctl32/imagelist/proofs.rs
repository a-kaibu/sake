//! 画像の並びの純な関数の証明。対象関数と入力範囲は docs/proofs.tsv。

use super::{FIRST_LIST, Kind, LIST_STEP, Opening, Part, Strip, after, cell, chunk, next_list, opening};

/// 任意の 28 バイトの見出しで、目印と版の違うものだけを断り、測った三つの印と 0 でない大きさのものだけを欄の値で受けること。
#[kani::proof]
#[kani::unwind(6)]
fn imagelist_opening() {
    let bytes: [u8; 28] = kani::any();
    let half = |at: usize| u32::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let marked = half(0) == 0x4C49 && half(2) == 0x0101;
    match opening(&bytes) {
        Opening::Refused => assert!(!marked),
        Opening::Unmeasured => {
            assert!(marked);
            assert!(!matches!(half(18), 0x10FF | 0x21 | 0x20) || half(6) == 0 || half(10) == 0 || half(12) == 0);
        }
        Opening::Head(head) => {
            assert!(marked && half(6) != 0 && half(10) != 0 && half(12) != 0);
            assert!(head.count == half(4) && head.capacity == half(6));
            assert!(head.size[0] == half(10) && head.size[1] == half(12));
            assert_eq!(head.background, half(14) | half(16) << 16);
            assert_eq!(half(18), match head.kind {
                Kind::Device => 0x10FF,
                Kind::SectionMasked => 0x21,
                Kind::Section => 0x20,
            });
        }
    }
}

/// どの形でも、見出しから始めて必ず終わり、色の画素、(マスクのある形だけ) マスクの画素、(装置の形だけ) 終わりの部分をこの順に一度ずつ読むこと。
#[kani::proof]
#[kani::unwind(12)]
fn imagelist_order() {
    let kind = match kani::any::<u8>() % 3 {
        0 => Kind::Device,
        1 => Kind::SectionMasked,
        _ => Kind::Section,
    };
    let (mut color, mut mask, mut tail) = (0u8, 0u8, 0u8);
    let mut part = Some(Part::Head);
    let mut steps = 0;
    while let Some(now) = part {
        steps += 1;
        assert!(steps <= 10);
        match now {
            Part::Bits(Strip::Color) => {
                assert!(mask == 0 && tail == 0);
                color += 1;
            }
            Part::Bits(Strip::Mask) => {
                assert!(color == 1 && tail == 0);
                mask += 1;
            }
            Part::Tail => {
                assert!(color == 1 && mask == 1);
                tail += 1;
            }
            Part::Head | Part::File(_) | Part::Info(_) | Part::Table(_) => {}
        }
        part = after(now, kind, kani::any());
    }
    assert_eq!((color, mask, tail), (1, u8::from(kind != Kind::Section), u8::from(kind == Kind::Device)));
}

/// 任意の残りと 4096 までの行の幅で、4096 バイトを超えず、残りを超えず、残りが行の倍数なら行の倍数を読み、必ず進むこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_chunk() {
    let (row, left): (u16, u16) = (kani::any(), kani::any());
    let (row, left) = (u32::from(row), u32::from(left));
    match chunk(row, left) {
        None => assert!(row == 0 || row > 4096),
        Some(bytes) => {
            assert!(row >= 1 && row <= 4096);
            assert!(bytes <= 4096 && bytes <= left);
            assert!(bytes == left || bytes > 4096 - row);
            assert!((bytes == 0) == (left == 0));
        }
    }
}

/// 帯に入る 16 ビットの番号と 8 ビットの大きさで、枠が画像の大きさを持ち、違う番号の枠が重ならないこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_cell() {
    let (first, second, width, height): (u8, u8, u8, u8) = (kani::any(), kani::any(), kani::any(), kani::any());
    let size = [u32::from(width), u32::from(height)];
    let [left, top, right, bottom] = cell(u32::from(first), size);
    assert!(right - left == size[0] && bottom - top == size[1]);
    assert!(right <= 4 * size[0]);
    if first != second {
        let other = cell(u32::from(second), size);
        assert!(right <= other[0] || other[2] <= left || bottom <= other[1] || other[3] <= top);
    }
}

/// 任意の最も大きいハンドルで、次のハンドルは NULL でなく、それより大きく、同じ間隔に並ぶこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_handles() {
    assert_eq!(next_list(None), Some(FIRST_LIST));
    let last: u32 = kani::any();
    match next_list(Some(last)) {
        Some(next) => assert!(next > last && next - last == LIST_STEP),
        None => assert!(last > u32::MAX - LIST_STEP),
    }
    assert!(FIRST_LIST != 0 && LIST_STEP != 0);
}
