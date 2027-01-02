//! 画像の並びの計算の証明。

use crate::layout::{Adding, Bench, Capacity, FIRST_LIST, Images, LIST_STEP, capacities, cell, expanse, frame, inside, next_list, room};
use crate::pixels::{CLR_NONE, scaled, speckled, under};
use crate::stream::{Kind, Opening, Part, Strip, Unread, after, chunk, opening};
use sake_raster::color::Rgb;
use sake_raster::geom::{Point, Size};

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
    match chunk(Unread { row, left }) {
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
    let [left, top, right, bottom] = cell(u32::from(first), size.into());
    assert!(right - left == size[0] && bottom - top == size[1]);
    assert!(right <= 4 * size[0]);
    if first != second {
        let other = cell(u32::from(second), size.into());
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

/// 16 ビットまでの番号と 8 ビットの大きさで、写す位置が枠の左上で、大きさが画像の大きさであること。任意の番号と大きさで負にならないこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_places() {
    let (index, width, height): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let size = [u32::from(width), u32::from(height)];
    let (Point { x: left, y: top }, Size { width: wide, height: high }) = frame(u32::from(index), size);
    let [x, y, _, _] = cell(u32::from(index), size.into());
    assert!(i64::from(left) == i64::from(x) && i64::from(top) == i64::from(y));
    assert!(wide == i32::from(width) && high == i32::from(height));
}

/// 任意の数で、持てる数が減らず、あふれなければ足した後の数が入ること。増やす数が 4 以上の 4 の倍数で、頼まれた数より小さくならないこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_room() {
    let (capacity, count, more, asked): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(count <= capacity);
    let Capacity { initial, grow } = capacities(Capacity { initial: kani::any(), grow: asked });
    assert!(initial <= i32::MAX as u32);
    assert!(grow >= 4 && grow % 4 == 0);
    assert!(asked > i32::MAX as u32 || (grow >= asked && (grow == 4 || grow - asked < 4)));
    let next = room(Adding { capacity, count, more, grow });
    assert!(next >= capacity);
    assert!(next == u32::MAX || next >= count.saturating_add(more));
    assert_eq!(next == capacity, count.saturating_add(more) <= capacity || capacity == u32::MAX);
}

/// 任意の位置と画素で、前の色になるのがマスクの黒い市松の画素と帯の外だけで、上の 8 ビットは画像のまま (帯の外は 0) であること。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_speckled() {
    let (x, y, image): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let fore = Rgb { red: kani::any(), green: kani::any(), blue: kani::any() };
    let color = u32::from(fore.red) << 16 | u32::from(fore.green) << 8 | u32::from(fore.blue);
    assert_eq!(speckled(Point { x, y }, None, kani::any(), fore), color);
    let veiled: bool = kani::any();
    let drawn = speckled(Point { x, y }, Some(image), veiled, fore);
    assert_eq!(drawn >> 24, image >> 24);
    let speck = !veiled && x % 2 == y % 2;
    assert_eq!(drawn & 0x00FF_FFFF, if speck { color } else { image & 0x00FF_FFFF });
}

/// 帯の中の任意の位置と、任意の大きさと帯で、切り詰めた矩形が負でなく、頼まれた大きさと帯を超えず、収まる矩形は変わらないこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_inside() {
    let (at, length): (i32, i32) = (kani::any_where(|&at: &i32| at >= 0), kani::any());
    let limit: u32 = kani::any();
    let Size { width, height } = inside(Point { x: at, y: at }, Size { width: length, height: length }, Size { width: limit, height: limit });
    assert_eq!(width, height);
    assert!(width >= 0 && width <= length.max(0));
    assert!(width == 0 || i64::from(at) + i64::from(width) <= i64::from(limit));
    if length >= 0 && i64::from(at) + i64::from(length) <= i64::from(limit) {
        assert_eq!(width, length);
    }
}

/// 任意の大きさの組で、作り直すのは入らないときだけで、新しい大きさが頼んだ大きさそのもので、続けて同じ大きさを入れても作り直さないこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_bench_grown() {
    let (bench, size): (Size<i32>, Size<i32>) = (kani::any(), kani::any());
    let grown = Bench(bench).grown(size);
    assert_eq!(grown.is_none(), size.width <= bench.width && size.height <= bench.height);
    assert!(grown.is_none_or(|kept| kept == size && Bench(kept).grown(size).is_none()));
}

/// 8 ビットの枠の数と大きさで、どの枠も帯に入り、終わりの枠が帯の最も下の段にあること。
#[kani::proof]
#[kani::unwind(5)]
fn imagelist_expanse() {
    let [cells, index, width, height] = kani::any::<[u8; 4]>().map(u32::from);
    let (wide, high) = expanse(Size { width, height }, cells);
    if index < cells {
        let [_, _, right, bottom] = cell(index, Size { width, height });
        assert!(right <= wide && bottom <= high);
        assert!(index + 1 < cells || bottom == high);
    }
}

/// -1 は終わりの次の枠、数の中の番号はその番号で、他は無い。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_slots() {
    let (index, count): (u32, u32) = (kani::any(), kani::any());
    match Images(count).slot(index) {
        Some(at) if index == u32::MAX => assert!(at == count),
        Some(at) => assert!(at == index && index < count),
        None => assert!(index != u32::MAX && index >= count),
    }
}

/// 上の 8 ビットが 255 の画素はそのままで、0 の画素は黒になり、他は各色が元の色以下になり、上の 8 ビットは変わらない。
#[kani::proof]
#[kani::unwind(5)]
fn imagelist_icon_scaled() {
    let color: [u8; 4] = kani::any();
    let out = scaled(color);
    assert!(out[3] == color[3]);
    if color[3] == 255 {
        assert!(out == color);
    }
    if color[3] == 0 {
        assert!(out == [0; 4]);
    }
    assert!(out[0] <= color[0] && out[1] <= color[1] && out[2] <= color[2]);
}

/// 任意の背景の色で、透ける画素の色が下の 24 ビットで、CLR_NONE だけが別に黒になること。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_under() {
    let color: u32 = kani::any();
    let Rgb { red, green, blue } = under(color);
    let packed = u32::from_le_bytes([red, green, blue, 0]);
    assert_eq!(packed, if color == CLR_NONE { 0 } else { color & 0x00FF_FFFF });
}
