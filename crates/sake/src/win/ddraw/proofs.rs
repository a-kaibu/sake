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



/// 参照を渡した後の数は渡した分だけ多く (0 へ回らない)、同じ分だけ手放せば元の数に戻る。持っている数より多くは手放せない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_then_dropping_keeps_the_count() {
    use super::refs::{dropped, lent};
    let (refs, count): (u32, u32) = kani::any();
    match lent(refs, count) {
        Some(after) => {
            assert_eq!(u64::from(after), u64::from(refs) + u64::from(count));
            assert_eq!(dropped(after, count), Some(refs));
        }
        None => assert!(u64::from(refs) + u64::from(count) > u64::from(u32::MAX)),
    }
    assert_eq!(dropped(refs, count).is_some(), count <= refs);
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

/// 版と記述: 全ての版で、GetCaps の語の数と記述の大きさは DDSCAPS2 の版かどうかで一緒に決まり、作る面・付いている面を渡すときの版の記述も同じ形になる。
/// 記述の大きさから戻した形は元の形で、ほかの大きさは形にならない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_versions_agree_on_their_records() {
    use super::faces::{DrawVersion, SurfaceVersion};
    use super::query::DescForm;
    use super::surface::form_of;
    let surface = match kani::any::<u8>() {
        0 => SurfaceVersion::First,
        1 => SurfaceVersion::Second,
        2 => SurfaceVersion::Third,
        3 => SurfaceVersion::Fourth,
        _other => SurfaceVersion::Seventh,
    };
    let later = matches!(surface, SurfaceVersion::Fourth | SurfaceVersion::Seventh);
    assert_eq!((surface.form().size(), surface.caps_words()), if later { (0x7c, 4) } else { (0x6c, 1) });
    assert_eq!(surface.attached().form(), surface.form());
    assert_eq!(surface.attached(), if later { surface } else { SurfaceVersion::First });
    let (draw, made) = match kani::any::<u8>() {
        0 => (DrawVersion::First, SurfaceVersion::First),
        1 => (DrawVersion::Second, SurfaceVersion::First),
        2 => (DrawVersion::Fourth, SurfaceVersion::Fourth),
        _other => (DrawVersion::Seventh, SurfaceVersion::Seventh),
    };
    assert_eq!(draw.surface(), made);
    let size: u32 = kani::any();
    match form_of(size) {
        Some(form) => assert_eq!(form.size(), size),
        None => assert!(size != DescForm::First.size() && size != DescForm::Second.size()),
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

use super::api::ClipperRefusal;
use super::blit::Rect;
/// 貸した DC の有無とハンドルの全ての組。記録と同じ数値で照合する (DDERR_NODC・DDERR_INVALIDPARAMS)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_returnable_dc() {
    let lent: Option<u32> = kani::any();
    let hdc: u32 = kani::any();
    let expected = match lent {
        None => Err(0x8876_024A),
        Some(dc) => if dc == hdc { Ok(()) } else { Err(0x8007_0057) },
    };
    assert_eq!(super::surface::returnable(lent, hdc), expected);
}

/// 装置の持つ本体の参照は、ソフトウェアの装置が 6、ハードウェアの装置が 7。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_device_holds() {
    use super::Rasterizer;
    let rasterizer = match kani::any::<u8>() % 4 {
        0 => Rasterizer::Rgb,
        1 => Rasterizer::Mmx,
        2 => Rasterizer::Hal,
        _ => Rasterizer::Tnl,
    };
    let holds = rasterizer.holds();
    assert_eq!(holds, if matches!(rasterizer, Rasterizer::Rgb | Rasterizer::Mmx) { 6 } else { 7 });
}

/// レンダーステートの既定: 描く仕組みに依らず同じステートが有効で、値が違うのはハードウェアの装置の 2 と 40 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_state_defaults() {
    use super::Rasterizer;
    use super::tables::state_default;
    let index: usize = kani::any();
    let hardware = if kani::any() { Rasterizer::Hal } else { Rasterizer::Tnl };
    let (soft, hard) = (state_default(Rasterizer::Rgb, index), state_default(hardware, index));
    if index == 2 || index == 40 {
        assert_eq!((soft, hard), (Some(0), Some(0xffff_ffff)));
    } else {
        assert_eq!(soft, hard);
    }
    if index >= 256 {
        assert_eq!(soft, None);
    }
}

/// 境の座標: 任意の 16 ビットの整数から 0.5 を引いた f32 は、その整数に戻る。任意のビットで、答えがあれば座標はその整数の 0.5 手前。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hal_edges_are_half_a_pixel_early() {
    use super::d3d::hal::pixel_edge;
    let edge: i16 = kani::any();
    assert_eq!(pixel_edge((f32::from(edge) - 0.5).to_bits()), Some(i32::from(edge)));
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    if let Some(found) = pixel_edge(bits)
        && let Ok(near) = i16::try_from(found)
    {
        assert!(value + 0.5 == f32::from(near));
    }
}

/// テクセルの境: 800 と 600 の大きさ (体験版の描画先) と 40・32 (guest/d3d7halcopy) の全ての境が、割った座標から戻る。
/// 任意のビットで、答えがあれば座標はその境 ÷ 大きさを丸めた値である。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hal_texels_come_back() {
    use super::d3d::hal::texel_edge;
    let size = match kani::any::<u8>() % 4 {
        0 => 800,
        1 => 600,
        2 => 40,
        _ => 32,
    };
    let at: u16 = kani::any();
    kani::assume(at <= size);
    assert_eq!(texel_edge((f32::from(at) / f32::from(size)).to_bits(), size), Some(at));
    let bits: u32 = kani::any();
    if let Some(found) = texel_edge(bits, size) {
        assert!(found <= size && (f32::from(found) / f32::from(size)).to_bits() == bits);
    }
}

/// シーンの出入り: 四つの組で、答えが DD_OK なのは中と外が変わるときだけで、断っても状態は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scenes_open_and_close() {
    let (inside, begin): (bool, bool) = kani::any();
    let (after, answer) = super::d3d::device::scene(inside, begin);
    assert_eq!(after, begin);
    assert_eq!(answer, if inside != begin { 0 } else if begin { 0x8876_02f8 } else { 0x8876_02f9 });
}

/// テクスチャのステージの書き込み: 任意のステートで自らを必ず書き、他を書くのは ADDRESS (12) の両軸だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_writes() {
    let index: u32 = kani::any();
    let [own, u, v] = super::tex::written(index);
    assert_eq!(own, Some(index));
    assert_eq!((u, v), if index == 12 { (Some(13), Some(14)) } else { (None, None) });
}

/// テクスチャのステージの既定: 任意の段とステートで、段による違いは COLOROP (1) と ALPHAOP (4) だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_defaults() {
    let (stage, state): (u32, u32) = kani::any();
    let value = super::texstate_default(stage, state);
    if stage != 0 && (state == 1 || state == 4) {
        assert_eq!(value, 1);
    } else {
        assert_eq!(value, super::texstate_default(0, state));
    }
    if state == 0 || state > 21 {
        assert_eq!(value, if state == 0 { 0xffff_ffff } else { 0 });
    }
}

/// 縮尺の番号: 256 までの全ての大きさの組と全ての番号で、五つの写像のどれも転送元の中の画素を指し、番号と共に戻らず、等倍なら同じ番号。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scaled_pixels_stay_in_the_source() {
    use super::blit::{Scale, scale_index};
    let (from, to, index): (u8, u8, u8) = kani::any();
    let scale = match kani::any::<u8>() { 0 => Scale::Across, 1 => Scale::Down, 2 => Scale::Device, 3 => Scale::DeviceAlpha, _other => Scale::Floor };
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
    let (format, low): (Format, u32) = (any_color(), kani::any());
    let key = u64::from(format.keyed(low));
    assert_eq!(key, u64::from(low) % (1 << (8 * format.bytes())));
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

/// 色として読む任意の形式。
///
/// # 契約
/// - 後: [`Format::COLORS`] のどれもありうる
fn any_color() -> Format {
    let which: usize = kani::any();
    kani::assume(which < Format::COLORS.len());
    Format::COLORS[which]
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
    let format = any_color();
    let depth = [0x100, 0x200, 0x1, 0x4][usize::from(kani::any::<u8>() & 3)];
    let caps = depth | (kani::any::<u32>() & 0x42);
    assert_eq!(super::Palette::fits(caps, format), depth == 0x4 && format.bytes() == 1);
}

/// 色の変換に使う形式の、赤・緑・青・α のビットの数と位置。
///
/// # 契約
/// - 後: 表示装置の変換する形式ならその場所、R8G8B8 と色でない形式なら `None`
const fn places(format: Format) -> Option<[(u32, u32); 4]> {
    match format {
        Format::Rgb32 => Some([(8, 16), (8, 8), (8, 0), (0, 0)]),
        Format::Argb32 => Some([(8, 16), (8, 8), (8, 0), (8, 24)]),
        Format::Rgb555 => Some([(5, 10), (5, 5), (5, 0), (0, 0)]),
        Format::Argb1555 => Some([(5, 10), (5, 5), (5, 0), (1, 15)]),
        Format::Rgb565 => Some([(5, 11), (6, 5), (5, 0), (0, 0)]),
        Format::Argb4444 => Some([(4, 8), (4, 4), (4, 0), (4, 12)]),
        Format::Indexed8 => Some([(8, 0), (8, 0), (8, 0), (0, 0)]),
        Format::Rgb24 | Format::Raw(_) => None,
    }
}

/// 色の変換: 全ての形式の組と全ての 32 ビットの画素で、転送先の色の上のビットは転送元の色の上のビットと同じで、
/// 転送先の下のビットは転送元のビットの繰り返し。色に使わないビットは 0。転送元に無い α は全て立つ (X1R5G5B5 から A1R5G5B5 だけは 0)。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_tints_keep_each_channel() {
    use super::tint::Tint;
    let (from, onto, raw): (Format, Format, u32) = (any_color(), any_color(), kani::any());
    let tint = Tint::new(from, onto);
    assert_eq!(tint.is_some(), from != Format::Rgb24 && onto != Format::Rgb24);
    // 番号の面へは変換しない ([`super::between::way`])。
    kani::assume(onto != Format::Indexed8);
    let (Some(tint), Some(source), Some(target)) = (tint, places(from), places(onto)) else { return };
    let out = tint.apply(raw);
    let mut used = 0u32;
    let which: usize = kani::any();
    kani::assume(which < 4);
    for (bits, shift) in target {
        used |= ((1u32 << bits) - 1) << shift;
    }
    assert_eq!(out & !used, 0);
    let ((bits, shift), (wide, place)) = (source[which], target[which]);
    let digit: u32 = kani::any();
    kani::assume(digit < wide);
    // 上から `digit` 番目のビット。
    let seen = out >> (place + wide - 1 - digit) & 1;
    let expected = if bits == 0 { u32::from(!matches!((from, onto), (Format::Rgb555, Format::Argb1555))) } else { raw >> (shift + bits - 1 - digit % bits) & 1 };
    assert_eq!(seen, expected);
}

/// 表示装置のキー: 色表でない全ての形式の組と全ての 32 ビットのキーと画素で、透けるのは、8 ビットに広げた三つの色がキーと同じ画素か、α が 0 の画素だけ。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_device_keys_match_one_color() {
    use super::tint::{Key, Tint};
    let (from, onto): (Format, Format) = (any_color(), any_color());
    let (low, raw): (u32, u32) = kani::any();
    let key = Key::device(from, onto, low);
    assert_eq!(key.is_some(), from != Format::Rgb24);
    kani::assume(from != Format::Indexed8);
    let read = if onto.bytes() == 4 { Format::Rgb32 } else { Format::Rgb565 };
    let (Some(key), Some(source), Some(asked)) = (key, Tint::new(from, Format::Rgb32), Tint::new(read, Format::Rgb32)) else { return };
    let clear = match from {
        Format::Argb32 => raw >> 24 == 0,
        Format::Argb1555 => raw & 0x8000 == 0,
        Format::Argb4444 => raw & 0xf000 == 0,
        Format::Rgb32 | Format::Rgb24 | Format::Rgb555 | Format::Rgb565 | Format::Indexed8 | Format::Raw(_) => false,
    };
    assert_eq!(key.drops(raw), clear || source.apply(raw) == asked.apply(low));
}

/// 転送の写し方: 色と、色でない代表の形式の全ての組と、置き場所・矩形・効果の全ての組で、CPU の写しとまとまりの写しと、変換の無い表示装置の写しは、
/// 一画素のバイト数の同じ面の間だけにある。変換は、転送元と転送先の形式のもの。
#[kani::proof]
#[kani::unwind(18)]
fn ddraw_ways_keep_the_pixel_size() {
    use super::between::{Shape, Side, Way, way};
    use super::tint::Tint;
    let (onto, from) = (Side::any(), Side::any());
    let shape = Shape { level: kani::any(), whole: kani::any(), aligned: kani::any(), keyed: kani::any(), mirrored: kani::any(), folded: kani::any() };
    match way(&onto, &from, shape) {
        Ok(Way::Pixels) => assert_eq!(onto.format, from.format),
        Ok(Way::Units) => assert!(onto.format == from.format && shape.level && !shape.keyed && !shape.mirrored),
        Ok(Way::Device { means: _, tint: None }) => assert_eq!(onto.format.bytes(), from.format.bytes()),
        Ok(Way::Device { means: _, tint }) => assert_eq!(tint, Tint::new(from.format, onto.format)),
        Err(_) => {}
    }
}

/// Lock の旗: 任意の旗で、断るのは測った八つの旗のほかのビットがあるときだけ。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_lock_flags() {
    const TAKEN: [u32; 8] = [0, 4, 5, 11, 12, 13, 14, 16];
    let (flags, bit): (u32, u32) = kani::any();
    kani::assume(bit < 32);
    // 受けない旗のビットが一つでもあれば断る。
    if flags >> bit & 1 == 1 && !TAKEN.contains(&bit) {
        assert!(!super::surface::lock_flags(flags));
    }
    // 受ける八つの旗のどの組も受ける。
    let mut set = 0u32;
    for at in TAKEN {
        set |= flags & 1 << at;
    }
    assert!(super::surface::lock_flags(set));
}

/// SetColorKey の旗: 任意の旗で、受けるのは転送元のキー (8) と、範囲の印 (1) を足したものだけ。知らない旗は転送先のキーより先に断る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_color_key_flags() {
    let flags: u32 = kani::any();
    let expected = match flags {
        8 | 9 => None,
        0 | 1 | 0x20.. => Some(0x8007_0057),
        _ => Some(0x8876_00dc),
    };
    assert_eq!(super::surface::key_flags(flags), expected);
}

/// ミップマップの段: 任意の辺で、数え終わりの段の辺は 1 画素で、その次は 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mipmaps_end_at_one_pixel() {
    let side: u32 = kani::any();
    let levels = super::create::levels_of(side);
    assert_eq!(levels == 0, side == 0);
    if side > 0 {
        assert_eq!(side >> (levels - 1), 1);
    }
}

/// 付いている面の照合: 任意の性質の二つの組で、当たるのは、求めたビットが一つはあり、その全てを面が持つときだけ。
#[kani::proof]
#[kani::unwind(33)]
fn ddraw_attachments_hold_every_asked_bit() {
    use super::desc::Caps2;
    let has: [u32; 4] = kani::any();
    let asked: [u32; 4] = kani::any();
    let of = |[caps, caps2, caps3, caps4]: [u32; 4]| Caps2 { caps, caps2, caps3, caps4 };
    let answer = of(has).answers(of(asked));
    let (word, bit): (usize, u32) = (kani::any(), kani::any());
    kani::assume(word < 4 && bit < 32);
    let (wants, holds) = (asked[word] >> bit & 1 == 1, has[word] >> bit & 1 == 1);
    // 求めたのに無いビットが一つでもあれば当たらない。
    assert!(!(answer && wants && !holds));
    assert!(!(answer && asked == [0; 4]));
    if !answer && asked != [0; 4] {
        assert!((0..4).any(|at| asked[at] & !has[at] != 0));
    }
}

/// Blt の計画: 任意の旗と DDBLTFX で、転送元の無い写しは無く、写しのキーは差し替えの値か面のキーだけで、キーの旗が無ければキーも無い。
/// 塗りの旗で塗れるのは転送元の無いときだけで、値は渡された値。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_blt_plan() {
    use super::desc::{BltFx, ColorKey};
    use super::transfer::{From, Onto, Paint, Work, plan};
    let flags: u32 = kani::any();
    let (effects, fill, low): (u32, u32, u32) = kani::any();
    let fx = BltFx { effects, fill_color: fill, src_key: ColorKey { low, high: kani::any() }, rest: kani::any(), ..BltFx::default() };
    let onto = Onto { depth: kani::any(), format: any_color() };
    let from: Option<Option<u32>> = kani::any();
    let fills = flags & 0x200_0400;
    match plan(flags, &fx, onto, from.map(From)) {
        Ok(Work::Copy { mirror, key }) => {
            assert!(from.is_some() && fills == 0);
            let expected = if flags & 0x1_0000 != 0 { Some(low) } else if flags & 0x8000 != 0 { from.unwrap() } else { None };
            assert_eq!(key, expected);
            assert_eq!((mirror.across, mirror.down), (flags & 0x800 != 0 && effects & 2 != 0, flags & 0x800 != 0 && effects & 4 != 0));
        }
        Ok(Work::Paint(Paint(value))) => {
            if fills != 0 {
                assert!(from.is_none() && value == fill);
                assert_eq!(onto.depth, fills == 0x200_0000);
            } else {
                assert!(flags & 0x2_0000 != 0 && (value == 0 || value == u32::MAX || value == 0xff_ffff));
            }
        }
        Ok(Work::MirrorOfNothing) => assert!(from.is_none() && flags & 0x800 != 0 && effects & 6 != 0),
        Err(error) => assert!(error & 0x8000_0000 != 0),
    }
    // 転送先のキーはどの組でも受けない。
    if flags & 0x6000 != 0 {
        assert!(plan(flags, &fx, onto, from.map(From)).is_err());
    }
}

/// CreateSurface の計画: 任意の性質・旗・大きさ・段と裏の面の数で、作る面の大きさは 1 から 65535、裏の面と段の数は 1 以上、
/// 場所の旗はシステムメモリか、ビデオメモリと装置の側かの一つの、どちらか一方。形式は指定しない面と R5G6B5 と 16 ビットの深度。
#[kani::proof]
#[kani::unwind(36)]
fn ddraw_surface_plans_are_consistent() {
    use super::create::{Body, Group, Pixels, plan};
    use super::desc::{Caps2, ColorKey, PixelFormat, SurfaceDesc};
    use super::faces::DrawVersion;
    let version = match kani::any::<u8>() { 0 => DrawVersion::First, 1 => DrawVersion::Second, 2 => DrawVersion::Fourth, _other => DrawVersion::Seventh };
    let (flags, caps, caps2, width, height): (u32, u32, u32, u32, u32) = kani::any();
    let (back_buffers, mipmaps, low, high): (u32, u32, u32, u32) = kani::any();
    let format = match kani::any::<u8>() {
        0 => PixelFormat { size: 32, flags: 0x40, four_cc: 0, bits: 16, masks: super::formats::colors(crate::win::pixels::Masks::RGB565, 0) },
        _other => PixelFormat { size: 32, flags: 0x400, four_cc: 0, bits: 16, masks: [0, 0xffff, 0, 0] },
    };
    let desc = SurfaceDesc { flags, caps: Caps2 { caps, caps2, caps3: 0, caps4: 0 }, width, height, back_buffers, mipmaps, src_blt: ColorKey { low, high }, format, ..SurfaceDesc::default() };
    let Ok(made) = plan(version, &desc, kani::any()) else { return };
    let system = made.caps.caps & super::DDSCAPS_SYSTEMMEMORY != 0;
    let (local, remote) = (made.caps.caps & super::DDSCAPS_LOCALVIDMEM != 0, made.caps.caps & super::DDSCAPS_NONLOCALVIDMEM != 0);
    assert!(system != (made.caps.caps & super::DDSCAPS_VIDEOMEMORY != 0));
    assert!(if system { !local && !remote } else { local != remote });
    if let Body::Pixels(Pixels { width, height, format: _, align }) = made.body {
        assert!((1..=0xffff).contains(&width) && (1..=0xffff).contains(&height) && align.is_power_of_two());
    }
    match made.group {
        Group::One => {}
        Group::Chain(backs) => assert!(backs > 0),
        Group::Parts { levels, faces } => assert!(levels > 0 && faces & !0xfc00 == 0 && (faces == 0 || made.caps.caps2 & 0xfc00 == faces & faces.wrapping_neg())),
    }
}

use super::api::ClipperRefusal;
use super::plane::Format;
use super::plane::Rect;
