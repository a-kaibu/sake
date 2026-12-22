//! Direct3D 9 の規則の証明: 段の大きさ、Clear と Lock の範囲、深度の形式、装置の設定の語、変換と版の番号。Windows 実機との照合は
//! guest/d3d9init.c・d3d9caps.c・d3d9pure.c の縦断試験。

use super::bits::{DepthFormat, clear_flags, full_chain, level_size, lockable, single_control};
use super::clear::clipped;
use super::declaration::plain_element;
use super::device::{Present, dialog_answer, is_transform};
use super::draw::numbers;
use super::factory::known_version;
use crate::win::geom::Rect;

/// 任意の座標の矩形。
fn any_rect() -> Rect<i32> {
    Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() }
}

/// 全ての段の数は、最後の段で初めてどちらも 1 になる数。段の一辺は 0 にならず、次の段は半分 (切り捨て)。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_level_sizes() {
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    let level: u32 = kani::any();
    kani::assume(level < 32);
    let size = level_size(width, level);
    assert!(size >= 1);
    assert!(size == width >> level || (size == 1 && width >> level == 0));
    assert_eq!(level_size(width, level + 1), (size >> 1).max(1));
    kani::assume(width != 0 && height != 0);
    let levels = full_chain(width, height);
    assert!((1..=32).contains(&levels));
    let one = |level: u32| level_size(width, level) == 1 && level_size(height, level) == 1;
    assert!(one(levels - 1));
    assert!(levels == 1 || !one(levels - 2));
}

/// Clear は、塗る物があり、在る物だけを塗る旗だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_clear_flags() {
    let flags: u32 = kani::any();
    let depth = match kani::any::<u8>() % 4 {
        0 => None,
        1 => Some(DepthFormat::D16),
        2 => Some(DepthFormat::D24S8),
        _ => Some(DepthFormat::D24X8),
    };
    let missing = (flags & 2 != 0 && depth.is_none()) || (flags & 4 != 0 && depth != Some(DepthFormat::D24S8));
    match clear_flags(flags, depth) {
        Some(read) => {
            assert!(flags & 7 != 0 && !missing);
            assert_eq!((read.target, read.depth), (flags & 1 != 0, flags & 2 != 0));
        }
        None => assert!(flags & 7 == 0 || missing),
    }
}

/// 深度の形式の語は往復し、測っていない語は形式にならない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_depth_formats() {
    let word: u32 = kani::any();
    match DepthFormat::from_word(word) {
        Some(format) => assert_eq!(format.word(), word),
        None => assert!(word != 80 && word != 75 && word != 77),
    }
}

/// Lock できる矩形は、面の中の空でない矩形だけで、同じ座標のまま返す。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_lock_rects() {
    let rect = any_rect();
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    let (left, top, right, bottom) = (i64::from(rect.left), i64::from(rect.top), i64::from(rect.right), i64::from(rect.bottom));
    let inside = left >= 0 && top >= 0 && left < right && top < bottom && right <= i64::from(width) && bottom <= i64::from(height);
    match lockable(&rect, width, height) {
        Some(part) => {
            assert!(inside);
            assert!((i64::from(part.left), i64::from(part.top), i64::from(part.right), i64::from(part.bottom)) == (left, top, right, bottom));
        }
        None => assert!(!inside),
    }
}

/// Clear の矩形は、両方に入る点だけを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_clear_rects() {
    let rect = any_rect();
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    let (x, y): (u32, u32) = (kani::any(), kani::any());
    let within = |left: i64, top: i64, right: i64, bottom: i64| i64::from(x) >= left && i64::from(x) < right && i64::from(y) >= top && i64::from(y) < bottom;
    let both = within(i64::from(rect.left), i64::from(rect.top), i64::from(rect.right), i64::from(rect.bottom)) && x < width && y < height;
    match clipped(rect, Rect { left: 0, top: 0, right: width, bottom: height }) {
        Some(part) => {
            assert!(part.left < part.right && part.top < part.bottom);
            assert_eq!(within(i64::from(part.left), i64::from(part.top), i64::from(part.right), i64::from(part.bottom)), both);
        }
        None => assert!(!both),
    }
}

/// 単精度にするのは精度の欄だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_single_control() {
    let control: u16 = kani::any();
    let single = single_control(control);
    assert_eq!(single & 0x0300, 0);
    assert_eq!(single | 0x0300, control | 0x0300);
}

/// 受ける頂点の要素は、流れ 0 の、4 の倍数の位置の、浮動小数か色の、既定の方法の要素だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_plain_elements() {
    let (stream, offset): (u16, u16) = (kani::any(), kani::any());
    let [kind, method, usage, index]: [u8; 4] = kani::any();
    let place = u32::from(offset) << 16 | u32::from(stream);
    let form = u32::from_le_bytes([kind, method, usage, index]);
    assert_eq!(plain_element([place, form]), stream == 0 && offset % 4 == 0 && kind <= 4 && method == 0 && usage <= 13);
}

/// 受けた設定の語は、読んで書いて変わらない。
#[kani::proof]
#[kani::unwind(58)]
fn d3d9_present_round_trip() {
    let words: [u32; 14] = kani::any();
    if let Some(present) = Present::from_words(words) {
        assert_eq!(present.words(), words);
        assert_eq!(words[8], 1);
        let settled = present.settled((kani::any(), kani::any()), 22).words();
        assert!(settled[3] >= 1 && settled[2] == if words[2] == 0 { 22 } else { words[2] });
        for index in 4..14 {
            assert_eq!(settled[index], words[index]);
        }
    }
}

/// 変換の番号は VIEW・PROJECTION・TEXTURE0 から 7・WORLDMATRIX の 256 個。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_transform_states() {
    let state: u32 = kani::any();
    let texture = state >= 16 && state - 16 < 8;
    let world = state >= 256 && state - 256 < 256;
    assert_eq!(is_transform(state), state == 2 || state == 3 || texture || world);
}

/// 受ける版は、デバッグの印の有る無しの 31 と 32 と、220 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_versions() {
    let version: u32 = kani::any();
    assert_eq!(known_version(version), version == 31 || version == 32 || version == 0x8000_001F || version == 0x8000_0020 || version == 220);
}

/// 扇は最初の頂点から、並びは重ならず、帯は一つずつずれて奇数番だけ初めの二つが入れ替わる。並びの三角形の頂点は番号の順に隙間なく続く。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_primitive_corners() {
    let kind: u32 = kani::any();
    let index: usize = kani::any();
    kani::assume(index < 1 << 30);
    match numbers(kind, index) {
        Some([a, b, c]) => match kind {
            4 => assert!(a == index * 3 && b == a + 1 && c == a + 2),
            5 => assert!(c == index + 2 && a + b == 2 * index + 1 && (a < b) == (index % 2 == 0) && a < c && b < c),
            6 => assert!(a == 0 && b == index + 1 && c == index + 2),
            _ => unreachable!(),
        },
        None => assert!(kind != 4 && kind != 5 && kind != 6),
    }
}

/// 一番下の旗だけが答えを決める。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_dialog_answers() {
    let flags: u32 = kani::any();
    assert_eq!(dialog_answer(flags), if flags % 2 == 1 { 0 } else { 0x8876_086C });
}
