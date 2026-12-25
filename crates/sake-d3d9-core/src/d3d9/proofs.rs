//! 状態に依らない規則と、状態の番号の証明: 段の大きさ、Clear の旗と Lock の範囲、深度の形式、変換の番号、頂点の並びの語。Windows 実機との
//! 照合は guest/d3d9init.c・d3d9pure.c・d3d9block.c の縦断試験。

use super::bits::{DepthFormat, clear_flags, full_chain, level_size, lock_part, lockable, single_control};
use super::state::{Key, Layout};
use crate::common::is_transform;
use sake_raster::geom::Rect;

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
    let depth = match kani::any::<u8>() % 6 {
        0 => None,
        1 => Some(DepthFormat::D16),
        2 => Some(DepthFormat::D24S8),
        3 => Some(DepthFormat::D16Lockable),
        4 => Some(DepthFormat::D32fLockable),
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

/// 深度の形式の語は往復し、他の語は形式にならない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_depth_formats() {
    let word: u32 = kani::any();
    match DepthFormat::from_word(word) {
        Some(format) => {
            assert_eq!(format.word(), word);
            assert_eq!(format.lockable(), word == 70 || word == 82);
        }
        None => assert!(word != 80 && word != 75 && word != 77 && word != 70 && word != 82),
    }
}

/// AddDirtyRect の矩形は、面の中の空でない矩形だけで、同じ座標のまま返す。Lock の矩形は左上が面の中なら、右と下を面の端までにする。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_lock_rects() {
    let rect : Rect<i32> = kani::any();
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
    let cornered = left >= 0 && top >= 0 && left < right && top < bottom && left < i64::from(width) && top < i64::from(height);
    match lock_part(&rect, width, height) {
        Some(part) => {
            assert!(cornered);
            let kept = (right.min(i64::from(width)), bottom.min(i64::from(height)));
            assert!((i64::from(part.left), i64::from(part.top), i64::from(part.right), i64::from(part.bottom)) == (left, top, kept.0, kept.1));
        }
        None => assert!(!cornered),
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

/// 変換の番号は VIEW・PROJECTION・TEXTURE0 から 7・WORLDMATRIX の 256 個。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_transform_states() {
    let state: u32 = kani::any();
    let texture = state >= 16 && state - 16 < 8;
    let world = state >= 256 && state - 256 < 256;
    assert_eq!(is_transform(state), state == 2 || state == 3 || texture || world);
}

/// 種類を渡して作るブロックが値を写す元は、128 番からの浮動小数点の定数だけが 128 番前で、他の番号と他の種類は自身。
#[kani::proof]
#[kani::unwind(9)]
fn d3d9_block_sources() {
    let register: u32 = kani::any();
    let wanted = if register < 128 { register } else { register - 128 };
    assert_eq!(Key::VertexFloat(register).first_source(), Key::VertexFloat(wanted));
    assert_eq!(Key::PixelFloat(register).first_source(), Key::PixelFloat(wanted));
    for key in [Key::VertexInt(register), Key::VertexBool(register), Key::PixelInt(register), Key::PixelBool(register), Key::Render(register), Key::Texture(register), Key::Stream(register), Key::Layout] {
        assert_eq!(key.first_source(), key);
    }
}

/// 頂点の並びの三語は、並びと互いに行き来し、他の語は受けない。
#[kani::proof]
#[kani::unwind(4)]
fn d3d9_layout_round_trip() {
    let words: [u32; 3] = kani::any();
    let [declaration, form, _] = words;
    if let Some(layout) = Layout::from_words(words) {
        let [first, second, third] = layout.words();
        let [a, b, c] = words;
        assert!(first == a && second == b && third == c);
        assert!(layout.form() == form);
    }
    let layout = match kani::any::<u8>() % 3 {
        0 => Layout::Unset,
        1 => Layout::Form(form),
        _ => Layout::Declared { declaration, form },
    };
    assert!(Layout::from_words(layout.words()) == Some(layout));
}
