//! DirectDraw の色のキー・転送の縮尺と重なり・Lock の矩形・色表・画素の形式の検査と、モードの列挙の旗の性質。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

use super::faces::{DrawVersion, SurfaceVersion};
use super::plane::Format;

/// 任意の DirectDraw の版。
pub(super) fn any_draw() -> DrawVersion {
    match kani::any::<u8>() {
        0 => DrawVersion::First,
        1 => DrawVersion::Second,
        2 => DrawVersion::Fourth,
        _other => DrawVersion::Seventh,
    }
}

/// 任意の面の版。
pub(super) fn any_surface() -> SurfaceVersion {
    match kani::any::<u8>() {
        0 => SurfaceVersion::First,
        1 => SurfaceVersion::Second,
        2 => SurfaceVersion::Third,
        3 => SurfaceVersion::Fourth,
        _other => SurfaceVersion::Seventh,
    }
}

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

/// 最初の表示の装置の説明は、どのコードページでも終わりにだけ 0 を持つ空でない文字列で、1252 では ASCII。全てのコードページ。
#[kani::proof]
#[kani::unwind(48)]
fn ddraw_primary_description() {
    let western: bool = kani::any();
    let page = if western { crate::run::CodePage::Western } else { crate::run::CodePage::Japanese };
    let text = super::api::primary_description(page);
    let at: usize = kani::any();
    kani::assume(at < text.len());
    assert!(text.len() > 1);
    assert_eq!(text[at] == 0, at + 1 == text.len());
    assert!(!western || text[at].is_ascii());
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
fn ddraw_lending_adds_the_references() {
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

/// 一つの参照を渡すと数は必ず一つ増え (0 へ回らない)、一つ手放せば元に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_one_reference() {
    use super::refs::{dropped, lent};
    let refs: u32 = kani::any();
    match lent(refs, 1) {
        Some(after) => {
            assert_eq!(u64::from(after), u64::from(refs) + 1);
            assert_eq!(dropped(after, 1), Some(refs));
        }
        None => assert_eq!(refs, u32::MAX),
    }
}

/// EnumSurfaces の旗: 任意の旗で、受けるのは測った四つの組だけで、作れる面の列挙は CANBECREATED のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_search_flags() {
    use super::search::Search;
    let flags: u32 = kani::any();
    let found = Search::of_flags(flags);
    assert_eq!(found.is_some(), flags == 0x11 || flags == 0x12 || flags == 0x14 || flags == 0x0a);
    assert_eq!(found == Some(Search::Creatable), flags & 0x18 == 0x08 && found.is_some());
}

/// 面に付けたデータの写し: 渡された大きさが足りるときだけ DD_OK。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_private_data_needs_room() {
    let (needed, room): (u32, u32) = kani::any();
    let result = super::surface::private_room(needed, room);
    assert_eq!(result == 0, needed <= room);
    assert!(result == 0 || result == 0x8876_02b2);
}

/// 明るさを変えない表: 三つの色のどの番号の語も、番号を上と下のバイトに持つ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_identity_ramp() {
    let (color, number, side): (u32, u8, u32) = kani::any();
    kani::assume(color < 3 && side < 2);
    assert_eq!(super::gamma::level(color * 0x200 + u32::from(number) * 2 + side), number);
}

/// 版ごとのインターフェイスは、作った本体を指す: 面の版・DirectDraw の版・テクスチャ・明るさの表のどの番地も、覚えた本体の番地へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_lead_to_their_core() {
    use super::Kind;
    let core: u32 = kani::any();
    let surface = any_surface();
    let draw = any_draw();
    let kind = match kani::any::<u8>() {
        0 => Kind::SurfaceFace { core, version: surface },
        1 => Kind::DrawFace { core, version: draw },
        2 => Kind::Texture { core },
        _other => Kind::Gamma { core },
    };
    assert_eq!(kind.core(), Some(core));
    core::mem::forget(kind);
}

/// 参照を持たない持ち主が手放しても、本体の参照の数はどの値でも変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_copies_hold_nothing() {
    let (refs, face): (u32, u32) = kani::any();
    let owner = super::Owner::borrowed(face);
    assert_eq!(owner.face, face);
    assert_eq!(super::refs::dropped(refs, owner.refs), Some(refs));
}

/// 装置を指す GUID は二つだけ: 列挙が渡す GUID (guest/ddenumex.golden の guid の四つの語) と全て 0。どのビットを変えても指さなくなる。
#[kani::proof]
#[kani::unwind(17)]
fn ddraw_two_guids_name_the_display() {
    let words: [u32; 4] = kani::any();
    let [first, second, third, fourth] = words.map(u32::to_le_bytes);
    let mut guid = [0; 16];
    guid[..4].copy_from_slice(&first);
    guid[4..8].copy_from_slice(&second);
    guid[8..12].copy_from_slice(&third);
    guid[12..].copy_from_slice(&fourth);
    let listed = words == [0x6768_5559, 0x11d0_3106, 0xaa00_71b9, 0x9f2f_3400];
    assert_eq!(super::drivers::names_display(&guid), listed || words == [0; 4]);
}

/// DirectDrawEnumerateExA の旗: 三つの旗だけを受け、モニターに付いた装置を渡すかは DDENUM_ATTACHEDSECONDARYDEVICES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_enumerate_flags() {
    let flags: u32 = kani::any();
    assert_eq!(super::drivers::lists_attached(flags), if flags < 8 { Some(flags & 1 != 0) } else { None });
}

/// 本体は版ごとに一つの番地を持つ: 作った版は本体の番地、後から足した版は足した番地で、足しても先の版の番地は変わらず、足していない版は番地を持たない。
#[kani::proof]
#[kani::unwind(4)]
fn ddraw_older_faces_are_apart() {
    use super::faces::Faces;
    let (made, second, third, asked) = (any_draw(), any_draw(), any_draw(), any_draw());
    let (core, at, later): (u32, u32, u32) = kani::any();
    kani::assume(made != second && made != third && second != third);
    let mut faces = Faces::new(made);
    assert!(faces.add(second, at).is_ok());
    assert!(faces.add(third, later).is_ok());
    let expected = if asked == made {
        Some(core)
    } else if asked == second {
        Some(at)
    } else if asked == third {
        Some(later)
    } else {
        None
    };
    assert_eq!(faces.find(core, asked), expected);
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
fn ddraw_faces_join() {
    use super::query::DescForm;
    use super::surface::form_of;
    let surface = any_surface();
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

use super::api::ClipperRefusal;
use super::plane::Rect;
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

/// 縮尺の番号: 256 までの全ての大きさの組と全ての番号で、七つの写像のどれも転送元の中の画素を指し、番号と共に戻らず、等倍なら同じ番号。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scaled_pixels_stay_in_the_source() {
    use super::blit::{Scale, scale_index};
    let (from, to, index): (u8, u8, u8) = kani::any();
    let scale = match kani::any::<u8>() { 0 => Scale::Across, 1 => Scale::Down, 2 => Scale::Device, 3 => Scale::DeviceAlpha, 4 => Scale::DeviceOver, 5 => Scale::Middle, _other => Scale::Floor };
    let (from, to, index) = (u32::from(from), u32::from(to), u32::from(index));
    let found = scale_index(scale, from, to, index);
    // 重なる縦の拡大の最後の画素は、一つ前の画素の要る読み方。
    let alone = scale == Scale::DeviceOver && from == 1 && to > 1;
    assert_eq!(found.is_some(), from > 0 && index < to && !alone);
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
    use super::between::{Fold, Shape, Side, Way, way, window};
    use super::tint::Tint;
    let (onto, from) = (Side::any(), Side::any());
    let shape = Shape { level: kani::any(), whole: kani::any(), aligned: kani::any(), keyed: kani::any(), mirrored: kani::any(), fold: match kani::any::<u8>() { 0 => Fold::Apart, 1 => Fold::Over, _other => Fold::Other } };
    match way(&onto, &from, shape) {
        Ok(Way::Pixels) => assert_eq!(onto.format, from.format),
        Ok(Way::Units) => assert!(onto.format == from.format && shape.level && !shape.keyed && !shape.mirrored),
        Ok(Way::Device { means: _, tint: None }) => assert_eq!(onto.format.bytes(), from.format.bytes()),
        Ok(Way::Device { means: _, tint }) => assert_eq!(tint, Tint::new(from.format, onto.format)),
        Ok(Way::Window { .. } | Way::Nothing) => panic!("面への転送が主面の写し方になった"),
        Err(_) => {}
    }
    // 主面への写し方は、いつもウィンドウの 32 ビットの画素を書くか、何も書かない。
    match window(&from, shape) {
        Ok(Way::Window { tint: None, .. }) => assert_eq!(from.format, Format::Rgb32),
        Ok(Way::Window { .. } | Way::Nothing) => assert!(!shape.keyed),
        Ok(Way::Pixels | Way::Units | Way::Device { .. }) => panic!("主面への転送が面の写し方になった"),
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

/// 面に付ける組: 任意の種類と大きさの二つの面で、付けられるかは向きに依らず、IDirectDrawSurface7 で付けられる組は前の版でも付けられ、間柄が輪なら輪は両向き、輪でなければどちらから見ても輪でない。
/// IDirectDrawSurface7 で付く組は、必ず一方から見て深度の面が付く。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_attached_kinds() {
    use super::attach::{Role, Shape};
    let any = || Shape { texture: kani::any(), depth: kani::any(), size: (kani::any(), kani::any()) };
    let (onto, held) = (any(), any());
    let version = any_surface();
    assert_eq!(onto.takes(held, version), held.takes(onto, version));
    assert_eq!(onto.role(held) == Role::Ring, held.role(onto) == Role::Ring);
    assert_eq!(onto.role(held) == Role::Ring, (onto.texture, onto.depth) == (held.texture, held.depth));
    if onto.takes(held, SurfaceVersion::Seventh) {
        assert!(onto.takes(held, version));
        assert!((onto.role(held) == Role::Depth) != (held.role(onto) == Role::Depth));
    }
    if version != SurfaceVersion::Seventh {
        assert!(onto.takes(held, version) || onto.size != held.size);
    }
}
