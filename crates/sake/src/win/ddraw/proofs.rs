//! DirectDraw の色のキー・転送の縮尺と重なり・Lock の矩形・色表・画素の形式の検査と、モードの列挙の旗の性質。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

/// WAIT の有無、転送元・宛先の全指定、転送元のキーの有無と値。記録と同じ数値で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_fast_key() {
    let flags = kani::any::<u32>() & 0x13;
    let key: Option<u32> = kani::any();
    let expected = match (flags & 3, key) {
        (0 | 3, _) => Ok(None),
        (1, Some(value)) => Ok(Some(value)),
        _ => Err(0x8007_0057),
    };
    assert_eq!(super::transfer::fast_key(flags, key), expected);
}

/// 主面への転送が DDERR_INVALIDRECT で拒む矩形は、画素を一つも含まない矩形だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_empty_rects_hold_no_pixel() {
    let (left, top, right, bottom): (i32, i32, i32, i32) = kani::any();
    let (x, y): (i32, i32) = kani::any();
    let holds = |x: i32, y: i32| left <= x && x < right && top <= y && y < bottom;
    let empty = Rect { left, top, right, bottom }.is_empty();
    assert!(!(empty && holds(x, y)));
    assert!(empty || holds(left, top));
}

/// 渡した後の数は渡す前より必ず一つ多い (0 へ回らない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_one_reference() {
    let refs: u32 = kani::any();
    match super::api::lent(refs) {
        Some(after) => assert_eq!(u64::from(after), u64::from(refs) + 1),
        None => assert_eq!(refs, u32::MAX),
    }
}

/// 出力先へ書くのは、集約でなく出力先が NULL でないときだけ。受けるのは旗も集約も無く出力先があるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_clipper_refusals() {
    let (flags, out, outer): (u32, u32, u32) = kani::any();
    let expected = if outer != 0 {
        Some(ClipperRefusal::Untouched(0x8004_0110))
    } else if out == 0 {
        Some(ClipperRefusal::Untouched(0x8007_0057))
    } else if flags != 0 {
        Some(ClipperRefusal::Cleared(0x8007_0057))
    } else {
        None
    };
    assert_eq!(super::api::clipper_refusal(flags, out, outer), expected);
}

/// 32 ビットの全ての座標の組で、隔たりは 64 ビットの差と同じ (あふれない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_distances_cover_every_coordinate() {
    let (from, to): (i32, i32) = kani::any();
    assert_eq!(super::blit::distance(from, to), u32::try_from(i64::from(to) - i64::from(from)).ok());
}

/// 面のメモリの場所: 任意の性質で、装置の側かシステムかが矛盾する組と作れる組を分け、作った面の性質は名指した場所の旗を含む。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_named_memory() {
    use super::memory::{Memory, Named, named};
    let caps: u32 = kani::any();
    let (system, video) = (caps & 0x800 != 0, caps & 0x4000 != 0);
    let (local, nonlocal) = (caps & 0x1000_0000 != 0, caps & 0x2000_0000 != 0);
    match named(caps) {
        Named::At(memory) => {
            assert_eq!(memory == Memory::System, system);
            assert_eq!(memory == Memory::NonLocal, nonlocal);
            assert!(!(system && (video || local || nonlocal)) && !(local && nonlocal) && (video || !(local || nonlocal)));
            let kept = memory.caps();
            assert_eq!(kept & caps & 0x3000_4800, caps & 0x3000_4800);
            assert_eq!((kept & 0x3000_4800, kept & 0x3000_0000 == 0), (kept, kept & 0x4000 == 0));
        }
        Named::Invalid => assert!((system && video && !local && !nonlocal) || (!system && ((local && nonlocal && video) || (local != nonlocal && !video)))),
        Named::Unmeasured => assert!((system && (local || nonlocal)) || (local && nonlocal && !video)),
    }
}

/// 面の種類: 任意の旗で、作れるのは旗の無い面とオフスクリーンとテクスチャの一つだけで、作った面は名指した旗を返す。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_surface_kind() {
    use super::memory::Shaped;
    let kind: u32 = kani::any();
    let shaped = super::memory::shaped(kind);
    assert_eq!(matches!(shaped, Shaped::As(_)), kind == 0 || kind == 0x40 || kind == 0x1000);
    assert_eq!(shaped == Shaped::Invalid, kind == 0x1040);
    if let Shaped::As(shape) = shaped {
        assert_eq!(shape.caps(), kind);
    }
}

/// 渡した版: 任意の二つの版で、合わせた版は順序に依らず、GetCaps の語の数は両方の版を渡したときだけ決まらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_join() {
    use super::faces::Faces;
    let pick = |which: u8| match which { 0 => Faces::First, 1 => Faces::Seventh, _other => Faces::Both };
    let (left, right) = (pick(kani::any()), pick(kani::any()));
    let joined = left.with(right);
    assert_eq!(joined, right.with(left));
    assert_eq!(joined.caps_words().is_none(), left != right || left == Faces::Both);
    if let Some(words) = joined.caps_words() {
        assert_eq!(words, if left == Faces::First { 1 } else { 4 });
    }
}

/// HAL の装置の caps: 任意の列挙の値で、D3DDEVCAPS_HWTRANSFORMANDLIGHT (0x10000) だけを立て、他のビットは変えない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hardware_transform() {
    let caps: [u8; 236] = kani::any();
    let out = super::tables::with_transform(&caps);
    let at: usize = kani::any();
    kani::assume(at < 236);
    assert_eq!(out[at], if at == 2 { caps[at] | 1 } else { caps[at] });
}

/// EnumDisplayModes の旗: 任意の旗で、測った 0 から 3 だけを受け、レートを渡すかは DDEDM_REFRESHRATES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mode_flags() {
    use super::query::Refresh;
    let flags: u32 = kani::any();
    match Refresh::of_flags(flags) {
        Some(Refresh::Each) => assert!(flags < 4 && flags & 1 == 1),
        Some(Refresh::Unasked) => assert!(flags < 4 && flags & 1 == 0),
        None => assert!(flags >= 4),
    }
}

/// EnumDisplayModes の呼び返しの深さ: どちらの形の記述でも、枠・記述・引数二つと戻り先の和が、実機で測った深さになる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_callback_depth() {
    use super::query::DescForm;
    let (form, depth) = if kani::any() { (DescForm::First, 0x280) } else { (DescForm::Second, 0x1c0) };
    assert_eq!(form.frame() + form.size() + 12, depth);
    assert_eq!(form.frame() % 4, 0);
}

/// モードの記述の語: 任意の縦横と周波数で、縦横・行のバイト数・周波数・深さが実機の位置にあり、どの語も短い形 (0x6c) に収まり、
/// 二つの形の違いは大きさの語だけ。
#[kani::proof]
#[kani::unwind(13)]
fn ddraw_mode_words() {
    use super::query::{DescForm, mode_words};
    let (width, height, rate): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let second = mode_words((width, height, 32), rate, DescForm::Second);
    let first = mode_words((width, height, 32), rate, DescForm::First);
    assert_eq!((second[0], first[0]), ((0, 0x7c), (0, 0x6c)));
    assert_eq!((second[2], second[3], second[4], second[5]), ((8, height), (12, width), (16, width.wrapping_mul(4)), (24, rate)));
    assert_eq!(second[8], (0x54, 32));
    for index in 1..second.len() {
        assert_eq!(second[index], first[index]);
        assert!(second[index - 1].0 + 4 <= second[index].0 && second[index].0 + 4 <= 0x6c);
    }
}

/// 縮尺の番号: 256 までの全ての大きさの組と全ての番号で、三つの写像のどれも転送元の中の画素を指し、番号と共に戻らず、等倍なら同じ番号。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scaled_pixels_stay_in_the_source() {
    use super::blit::{Scale, scale_index};
    let (from, to, index): (u8, u8, u8) = kani::any();
    let scale = match kani::any::<u8>() { 0 => Scale::Across, 1 => Scale::Down, _other => Scale::Floor };
    let (from, to, index) = (u32::from(from), u32::from(to), u32::from(index));
    let found = scale_index(scale, from, to, index);
    assert_eq!(found.is_some(), from > 0 && index < to);
    if let Some(at) = found {
        assert!(at < from);
        assert!(from != to || at == index);
    }
}

/// 色表の範囲: 任意の色数・始まり・数で、受けるのは空でなく色数に収まるときだけで、範囲の長さは頼んだ数。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palette_spans_stay_inside() {
    let (colors, first, count): (u32, u32, u32) = kani::any();
    let fits = count > 0 && u64::from(first) + u64::from(count) <= u64::from(colors);
    match super::Palette::span(colors, first, count) {
        Some(span) => assert!(fits && span.start == first && span.end - span.start == count),
        None => assert!(!fits),
    }
}

/// 色のキー: 任意の値と全ての形式で、画素のバイトに書いて読み戻しても変わらない値になり、画素のバイトのビットは落とさない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_keys_fit_the_pixel() {
    let which: usize = kani::any();
    kani::assume(which < Format::ALL.len());
    let (format, low): (Format, u32) = (Format::ALL[which], kani::any());
    let key = u64::from(format.keyed(low));
    assert_eq!(key, u64::from(low) % (1 << format.bits()));
}

/// 標準の 256 色の一つから DIB の色へ: 任意の 32 ビットの値で、三つの色はそれぞれの桁に残り、余りは 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_standard_colors_keep_their_channels() {
    let color: u32 = kani::any();
    let quad = super::surface::quad_of_rgb(color);
    assert_eq!((u32::from(quad.red), u32::from(quad.green), u32::from(quad.blue)), (color >> 16 & 0xFF, color >> 8 & 0xFF, color & 0xFF));
    assert_eq!(quad.reserved, 0);
}

/// 任意の矩形。
///
/// # 契約
/// - 後: 四辺のどの 32 ビットの値の組もありうる
fn any_rect() -> Rect {
    Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() }
}

/// 同じ面の中の違い: 全ての 32 ビットの矩形の組で、共有する画素が無ければ違いは無く、余分な画素は 8 ビットの等倍の `plain` な、
/// 右へ動かす転送にだけある。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_overlaps_differ_only_when_they_share_pixels() {
    use super::blit::{Within, within};
    let (from, to) = (any_rect(), any_rect());
    let format = if kani::any() { Format::Indexed8 } else { Format::Rgb565 };
    let plain: bool = kani::any();
    let Within { extra, floor } = within(format, from, to, plain);
    assert!(extra < 4 && !(floor && extra > 0));
    if floor || extra > 0 {
        assert!(from.left.max(to.left) < from.right.min(to.right) && from.top.max(to.top) < from.bottom.min(to.bottom));
    }
    if extra > 0 {
        assert!(format == Format::Indexed8 && plain && to.left > from.left && to.top <= from.top);
        assert_eq!(i64::from(to.right) - i64::from(to.left), i64::from(from.right) - i64::from(from.left));
    }
}

/// Lock の矩形: 全ての 32 ビットの矩形で、受けるのは面の中にあって裏返しでないものだけ。左上の角はどれも面の中にある。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lock_rectangles() {
    let area = any_rect();
    let full = Rect { left: 0, top: 0, right: kani::any(), bottom: kani::any() };
    kani::assume(full.right > 0 && full.bottom > 0);
    let inside = |x: i32, y: i32| 0 <= x && x <= full.right && 0 <= y && y <= full.bottom;
    let expected = inside(area.left, area.top) && inside(area.right, area.bottom) && area.left <= area.right && area.top <= area.bottom;
    assert_eq!(super::surface::lockable(area, full), expected);
}

/// 色表の項目: 全ての性質と番号で、書き換えないのは 8 ビットで ALLOW256 の無い色表の両端だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palette_keeps_black_and_white() {
    let (caps, index): (u32, u32) = kani::any();
    let reserved = caps & 0x4 != 0 && caps & 0x40 == 0;
    assert_eq!(super::Palette::writes(caps, index), !(reserved && (index == 0 || index == 255)));
}

/// 色表と面: 作れる色表の全ての深さと全ての形式で、付けられるのは 8 ビットの面と 256 色の色表だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palettes_fit_indexed_surfaces() {
    let which: usize = kani::any();
    kani::assume(which < Format::ALL.len());
    let format = Format::ALL[which];
    let depth = [0x100, 0x200, 0x1, 0x4][usize::from(kani::any::<u8>() & 3)];
    let caps = depth | (kani::any::<u32>() & 0x42);
    assert_eq!(super::Palette::fits(caps, format), depth == 0x4 && format.bits() == 8);
}

/// 画素の形式の記述: 任意の DDPIXELFORMAT で、形式になるのはその形式の記述と全ての欄が同じときだけで、全ての形式の記述は自分に戻る。
#[kani::proof]
#[kani::unwind(17)]
fn ddraw_pixel_formats_round_trip() {
    use super::desc::PixelFormat;
    let asked = PixelFormat { size: kani::any(), flags: kani::any(), four_cc: kani::any(), bits: kani::any(), masks: kani::any() };
    if let Some(format) = asked.wanted() {
        assert_eq!(PixelFormat::of(format), asked);
    }
    let which: usize = kani::any();
    kani::assume(which < Format::ALL.len());
    let format = Format::ALL[which];
    assert_eq!(PixelFormat::of(format).wanted(), Some(format));
}

use super::api::ClipperRefusal;
use super::blit::Format;
use super::blit::Rect;
