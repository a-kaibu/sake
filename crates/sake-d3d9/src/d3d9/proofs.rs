//! Direct3D 9 の規則の証明: Clear の範囲、装置の設定の語、版の番号。Windows 実機との照合は
//! guest/d3d9init.c・d3d9caps.c・d3d9pure.c の縦断試験。

use super::bind::takes_frequency;
use super::buffer::Width;
use super::clear::clipped;
use super::copy::{extent, placed};
use super::declaration::plain_element;
use super::device::dialog_answer;
use super::draw::Primitive;
use super::factory::known_version;
use super::image::Shape;
use super::query::Asked;
use super::settle::Present;
use super::texture::{Form, Place};
use sake_raster::geom::Rect;

/// 面と段の番号はゲストの渡したままで、立方体の面は六つ、他は一つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_cube_places() {
    let (face, level): (u32, u32) = (kani::any(), kani::any());
    let place = Place::of(face, level);
    assert!(u32::try_from(place.face) == Ok(face) && u32::try_from(place.level) == Ok(level));
    let form = if kani::any() { Form::Cube } else { Form::Flat };
    assert_eq!(form.faces() == 6, form == Form::Cube);
    assert!(form.faces() == 6 || form.faces() == 1);
}

/// Clear の矩形は、両方に入る点だけを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_clear_rects() {
    let rect : Rect<i32> = kani::any();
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
    let index: usize = kani::any();
    kani::assume(index < 1 << 30);
    let [a, b, c] = Primitive::List.numbers(index);
    assert!(a == index * 3 && b == a + 1 && c == a + 2);
    let [a, b, c] = Primitive::Strip.numbers(index);
    assert!(c == index + 2 && a + b == 2 * index + 1 && (a < b) == (index % 2 == 0) && a < c && b < c);
    let [a, b, c] = Primitive::Fan.numbers(index);
    assert!(a == 0 && b == index + 1 && c == index + 2);
}

/// 場面の中だけ断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_dialog_answers() {
    let scene: bool = kani::any();
    assert_eq!(dialog_answer(scene), if scene { 0x8876_086C } else { 0 });
}

/// UpdateSurface の写した先の矩形は、面の中に収まるときだけ同じ左上で受ける。写す矩形の幅と高さは右と左、下と上の差。
#[kani::proof]
#[kani::unwind(3)]
fn d3d9_copies_stay_inside() {
    let part = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let [width, height] = extent(part);
    assert_eq!(i64::from(width), (i64::from(part.right) - i64::from(part.left)).max(0));
    assert_eq!(i64::from(height), (i64::from(part.bottom) - i64::from(part.top)).max(0));
    let shape = Shape { format: kani::any(), usage: kani::any(), pool: kani::any(), width: kani::any(), height: kani::any() };
    let corner: [i32; 2] = [kani::any(), kani::any()];
    let [left, top] = corner.map(i64::from);
    let inside = left >= 0 && top >= 0 && left + i64::from(width) <= i64::from(shape.width) && top + i64::from(height) <= i64::from(shape.height);
    match placed(corner, [width, height], shape) {
        Some([x, y]) => assert!(inside && i64::from(x) == left && i64::from(y) == top),
        None => assert!(!inside),
    }
}

/// インデックスの形式は INDEX16 と INDEX32 だけで、幅は 2 と 4 バイト。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_index_widths() {
    let format: u32 = kani::any();
    match Width::from_format(format) {
        Some(width) => assert!(matches!((format, width.bytes()), (101, 2) | (102, 4))),
        None => assert!(format != 101 && format != 102),
    }
}

/// 図形の頂点の数は、並びなら個数の三倍、帯と扇なら個数に二を足した数で、32 ビットに収まらないときだけ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_vertex_counts() {
    let count: u32 = kani::any();
    let (kind, wanted) = match kani::any::<u8>() % 3 {
        0 => (Primitive::List, u64::from(count) * 3),
        1 => (Primitive::Strip, u64::from(count) + 2),
        _ => (Primitive::Fan, u64::from(count) + 2),
    };
    match kind.vertices(count) {
        Some(vertices) => assert_eq!(u64::from(vertices), wanted),
        None => assert!(wanted > u64::from(u32::MAX)),
    }
}

/// 受ける割合は、0 でなく、インデックスと実体の印の両方は無く、実体の印は 0 番の流れに付かないもの。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_stream_frequencies() {
    let (stream, setting): (u32, u32) = (kani::any(), kani::any());
    let (indexed, instanced) = (setting >> 30 & 1 == 1, setting >> 31 == 1);
    assert_eq!(takes_frequency(stream, setting), setting != 0 && !(indexed && instanced) && !(instanced && stream == 0));
}

/// クエリの種類の語は往復し、作れるのは六つだけで、答えは種類の決まった大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_query_kinds() {
    let word: u32 = kani::any();
    match Asked::from_word(word) {
        Some(asked) => {
            assert_eq!(asked.word(), word);
            assert_eq!(asked.size(), if word == 19 { 20 } else if word == 10 || word == 12 { 8 } else { 4 });
        }
        None => assert!(word < 8 || (word > 12 && word != 19)),
    }
}
