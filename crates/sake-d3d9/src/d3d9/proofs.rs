//! Direct3D 9 の規則の証明: 段の大きさ、Clear と Lock の範囲、深度の形式、装置の設定の語、変換と版の番号。Windows 実機との照合は
//! guest/d3d9init.c・d3d9caps.c・d3d9pure.c の縦断試験。

use super::bind::takes_frequency;
use super::bits::{DepthFormat, clear_flags, full_chain, level_size, lock_part, lockable, single_control};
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
use super::state::{Key, Layout};
use sake_ddraw::d3d::is_transform;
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
