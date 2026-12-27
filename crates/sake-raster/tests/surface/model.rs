//! 転送の単純な模型と、値の作り方。

use super::*;

/// 画素 (x, y) が矩形の中か。
pub(super) fn inside(rect: Rect, x: u32, y: u32) -> bool {
    let (x, y) = (i64::from(x), i64::from(y));
    i64::from(rect.left) <= x && x < i64::from(rect.right) && i64::from(rect.top) <= y && y < i64::from(rect.bottom)
}

pub(super) fn format() -> impl Strategy<Value = Format> {
    prop::sample::select(Format::COLORS.to_vec())
}

/// 前に何も無い転送元。
pub(super) fn source(bytes: &[u8], plane: Plane) -> Source<'_> {
    Source { bytes, plane, lead: [0; 3] }
}

pub(super) const ORIGIN: Point<i32> = Point { x: 0, y: 0 };

/// 転送の模型: 転送先の画素 (x, y) が受け取る転送元の値。書かなければ `None`。
/// 番号の式は kikizake の src/model/ddraw.rs の形 (誤差の始まり e と、(e + i×元) ÷ 先)。
pub(super) fn modelled(source: &Source<'_>, transfer: &Transfer, x: i32, y: i32) -> Option<u32> {
    let Transfer { from, to, key, mirror, within, means, tint } = *transfer;
    assert_eq!((means, tint), (Means::Processor, None), "CPU の転送の模型");
    let index = |at: i32, start: i32, end: i32, size: i32, flip: bool, wide: bool| -> i32 {
        let span = end.wrapping_sub(start);
        let i = if flip { end.wrapping_sub(1).wrapping_sub(at) } else { at.wrapping_sub(start) };
        let floor = source.plane.format() == Format::Rgb24 || mirror.across || mirror.down || within.floor;
        let error = if size == span || floor {
            0
        } else if size < span {
            size.wrapping_sub(i32::from(wide)).div_euclid(2)
        } else {
            size.div_euclid(span).div_euclid(2).wrapping_mul(span).wrapping_add(span.div_euclid(2))
        };
        error.wrapping_add(i.wrapping_mul(size)).div_euclid(span).min(size.wrapping_sub(1))
    };
    if y < to.top || y >= to.bottom || x >= to.right {
        return None;
    }
    let sy = from.top.wrapping_add(index(y, to.top, to.bottom, from.bottom.wrapping_sub(from.top), mirror.down, false));
    if x < to.left {
        if to.left.wrapping_sub(x) > i32::from(within.extra) {
            return None;
        }
        // 左の余分な画素: 動かす前の番地のバイト。
        let at = i64::from(sy).wrapping_mul(i64::from(source.plane.pitch())).wrapping_add(i64::from(from.left)).wrapping_sub(i64::from(to.left.wrapping_sub(x)));
        let byte = match usize::try_from(at) {
            Ok(at) => source.bytes[at],
            Err(_) => source.lead[usize::try_from(at.wrapping_add(3)).unwrap()],
        };
        return Some(u32::from(byte));
    }
    let sx = from.left.wrapping_add(index(x, to.left, to.right, from.right.wrapping_sub(from.left), mirror.across, true));
    source.plane.get(source.bytes, Point { x: u32::try_from(sx).unwrap(), y: u32::try_from(sy).unwrap() }).filter(|value| key != Some(Key::Whole(*value)))
}

/// 表示装置の変換する、色表でない形式。
pub(super) fn colored() -> impl Strategy<Value = Format> {
    prop::sample::select(vec![Format::Rgb32, Format::Argb32, Format::Rgb555, Format::Rgb565, Format::Argb1555, Format::Argb4444])
}

/// 形式の赤・緑・青・α の、ビットの数と位置。
pub(super) fn fields(format: Format) -> [(u32, u32); 4] {
    match format {
        Format::Rgb32 => [(8, 16), (8, 8), (8, 0), (0, 24)],
        Format::Argb32 => [(8, 16), (8, 8), (8, 0), (8, 24)],
        Format::Rgb555 => [(5, 10), (5, 5), (5, 0), (0, 15)],
        Format::Rgb565 => [(5, 11), (6, 5), (5, 0), (0, 16)],
        Format::Argb1555 => [(5, 10), (5, 5), (5, 0), (1, 15)],
        Format::Argb4444 => [(4, 8), (4, 4), (4, 0), (4, 12)],
        Format::Rgb24 | Format::Indexed8 | Format::Raw(_) => panic!("色のある形式だけ"),
    }
}

/// 画素の値の四つの色を 8 ビットに広げた値。広げ方は、色のビットの並びを繰り返した文字列の上の 8 桁。無い色は `None`。
pub(super) fn unpacked(format: Format, raw: u32) -> [Option<u32>; 4] {
    fields(format).map(|(bits, shift)| {
        let digits: String = (0..bits).rev().map(|bit| if raw >> shift >> bit & 1 == 1 { '1' } else { '0' }).collect();
        (bits > 0).then(|| u32::from_str_radix(&digits.chars().cycle().take(8).collect::<String>(), 2).unwrap())
    })
}

/// 8 ビットの四つの色の、上のビットだけを残した画素の値。
pub(super) fn packed(format: Format, colors: [Option<u32>; 4]) -> u32 {
    fields(format).into_iter().zip(colors).fold(0, |raw, ((bits, shift), color)| {
        if bits == 0 { raw } else { raw | color.unwrap() >> 8u32.wrapping_sub(bits) << shift }
    })
}

pub(super) fn pixel(plane: &Plane, bytes: &[u8], x: u32, y: u32) -> u32 {
    plane.get(bytes, Point { x, y }).unwrap()
}

/// 表示装置の写像: 転送先の画素の中心を、拡大なら端の画素の中心から中心まで、縮小なら端から端までの直線で戻した画素。
/// 二つの画素の境に当たれば、`late` か歩みが整数なら後の画素、さもなければ前の画素。
pub(super) fn reached(from: u32, to: u32, i: u32, late: bool) -> u32 {
    let (rise, run) = if from < to { (from.wrapping_sub(1), to.wrapping_sub(1)) } else { (from, to) };
    let whole = |k: u32| i.wrapping_mul(2).wrapping_add(1).wrapping_mul(rise).cmp(&k.wrapping_mul(run).wrapping_mul(2));
    // 位置を超えない一番大きい境。
    let at = (0..=from).rev().find(|k| whole(*k).is_ge()).unwrap();
    let on_edge = whole(at).is_eq() && !late && from != to && !rise.is_multiple_of(run);
    at.wrapping_sub(u32::from(on_edge)).min(from.wrapping_sub(1))
}

/// 面の中の空でない矩形。
pub(super) fn rect_in(width: u32, height: u32) -> impl Strategy<Value = Rect> {
    (0..width, 0..height).prop_flat_map(move |(left, top)| {
        (1..=width.wrapping_sub(left), 1..=height.wrapping_sub(top)).prop_map(move |(w, h)| Rect::at(Point { x: left, y: top }, Size { width: w, height: h }).unwrap())
    })
}

pub(super) fn contents(plane: Plane) -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(any::<u8>(), usize::try_from(plane.bytes()).unwrap())
}
