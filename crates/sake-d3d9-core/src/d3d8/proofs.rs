//! 状態の番号と、面の形と Lock の範囲の証明: 初めの値の語の数、塊の種類の覚える状態、画素の並び、旗、収まる範囲、面の記述。Windows 実機との照合は guest/d3d8state.c と d3d8lock.c の縦断試験。

use sake_raster::geom::Size;
use super::create::buffers::{Asked, placeable};
use super::cursor::scaled;
use super::texture::Form;
use super::update::Layout;
use super::device::{Behavior, behavior, settled_view};
use super::image::{Area, LockFlags, Held, Shape, Span, packing, takes_flags};
use super::shading::{code_tail, declaration_tail};
use super::state::Key;
use super::update::level_part;
use sake_raster::geom::Rect;

/// 初めの値の語の数は状態の種類で決まり、描画の状態と段の状態は数の中の番号だけにある。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_initial_values() {
    let (index, state): (u32, u32) = (kani::any(), kani::any());
    let words = |key: Key| key.initial().map(<[u32]>::len);
    assert!(words(Key::Render(index)).is_none_or(|len| len == 1 && index < 256));
    assert_eq!(words(Key::Stage(index, state)), (index < 8 && state < 30).then_some(1));
    assert_eq!(words(Key::Transform(index)), Some(16));
    assert_eq!(words(Key::Material), Some(17));
    assert_eq!((words(Key::Plane(index)), words(Key::VertexConstant(index)), words(Key::PixelConstant(index))), (Some(4), Some(4), Some(4)));
    assert_eq!((words(Key::Texture(index)), words(Key::VertexShader), words(Key::PixelShader), words(Key::Palette)), (Some(1), Some(1), Some(1), Some(1)));
    assert_eq!((words(Key::Stream(index)), words(Key::Indices)), (Some(2), Some(2)));
    assert_eq!((words(Key::Viewport), words(Key::Light(index)), words(Key::LightOn(index))), (None, None, None));
}

/// 表を引かない状態は、全ての塊 (1) が覚え、画素の塊 (2) と頂点の塊 (3) のどちらか一つだけが覚える。知らない種類は何も覚えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_block_kinds() {
    let (index, kind): (u32, u32) = (kani::any(), kani::any());
    let (key, own) = match kani::any::<u8>() % 9 {
        0 => (Key::VertexShader, 3),
        1 => (Key::VertexConstant(index), 3),
        2 => (Key::Light(index), 3),
        3 => (Key::LightOn(index), 3),
        4 => (Key::PixelShader, 2),
        5 => (Key::PixelConstant(index), 2),
        6 => (Key::Transform(index), 1),
        7 => (Key::Viewport, 1),
        _ => (Key::Material, 1),
    };
    assert_eq!(key.covered(kind), kind == 1 || kind == own);
}

/// 塊の一辺は 1 か 4、バイト数は 1 から 16。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_packings() {
    if let Some(packing) = packing(kani::any()) {
        assert!(packing.side == 1 || packing.side == 4);
        assert!((1..=16).contains(&packing.bytes));
        assert!(packing.side == 1 || packing.bytes >= 8);
    }
}

/// 独りの面と立方体・立体の初めでない段は、書き捨てと上書きしない旗を受けない。DEFAULT のテクスチャは D3DLOCK_READONLY と D3DLOCK_DISCARD を一緒に受けない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_lock_flags() {
    let (pool, usage, flags, first): (u32, u32, u32, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    let shape = Shape { format: 21, usage, pool, samples: 0, width: 1, height: 1, depth: 1 };
    let plain = flags & !(0x10 | 0x800 | 0x8000) == 0;
    assert_eq!(takes_flags(Held::Own, shape, LockFlags(flags)), plain);
    assert_eq!(takes_flags(Held::Solid { first: false }, shape, LockFlags(flags)), plain);
    assert!(pool == 0 || takes_flags(Held::Flat { first }, shape, LockFlags(flags)));
    if takes_flags(Held::Flat { first }, shape, LockFlags(flags)) && pool == 0 {
        assert!(flags & 0x2010 != 0x2010);
        assert!(plain || (first && flags & 0x2000 != 0));
    }
    assert!(!takes_flags(Held::Solid { first }, shape, LockFlags(flags)) || plain || (first && usage & 0x200 != 0 && flags & 0x2000 != 0));
}

/// 収まる範囲は、空でなく、面の中にあり、左上が塊の境にある。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_spans() {
    // 塊の一辺が 1 と 4、塊のバイト数が 2・4・8 の形式。
    let format = match kani::any::<u8>() % 3 {
        0 => 21,
        1 => 23,
        _ => 0x3154_5844,
    };
    let shape = Shape { format, usage: 0, pool: 0, samples: 0, width: kani::any(), height: kani::any(), depth: kani::any() };
    let rect = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let span = Span { rect, front: kani::any(), back: kani::any() };
    if span.fits(shape) {
        assert!(0 <= rect.left && rect.left < rect.right && i64::from(rect.right) <= i64::from(shape.width));
        assert!(0 <= rect.top && rect.top < rect.bottom && i64::from(rect.bottom) <= i64::from(shape.height));
        assert!(0 <= span.front && span.front < span.back && i64::from(span.back) <= i64::from(shape.depth));
        assert!(format != 0x3154_5844 || (rect.left % 4 == 0 && rect.top % 4 == 0));
    }
}

/// 面と立体の段の記述は、種類の番号と、形の語そのもの。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_descriptions() {
    let shape = Shape { format: 21, usage: kani::any(), pool: kani::any(), samples: kani::any(), width: kani::any(), height: kani::any(), depth: kani::any() };
    let size: u32 = kani::any();
    let [format, kind, usage, pool, bytes, samples, width, height] = shape.surface_desc(size);
    assert_eq!((format, kind, usage, pool), (21, 1, shape.usage, shape.pool));
    assert_eq!((bytes, samples, width, height), (size, shape.samples, shape.width, shape.height));
    let boxed = shape.volume_desc();
    if let Some(words) = boxed {
        assert_eq!((words[0], words[1], words[2], words[3]), (21, 2, shape.usage, shape.pool));
        assert_eq!((words[5], words[6], words[7]), (shape.width, shape.height, shape.depth));
    }
}

/// 値だけの語の数は、宣言の定数が 60 語まで、コードの注釈が 32767 語まで。引数の印のある語の後ろは 0。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_token_lengths() {
    let token: u32 = kani::any();
    let declared = declaration_tail(token);
    assert!(declared <= 60 && declared % 4 == 0);
    assert!(declared == 0 || token >> 29 == 4);
    let tail = code_tail(token);
    assert!(tail <= 0x7FFF);
    assert!(tail == 0 || token < 0x8000_0000);
    assert!(tail == 0 || token & 0xFFFF == 0xFFFE || tail == 5);
}

/// 書き換えた所の段の矩形は段の中にあり、元の矩形の全ての画素の行き先を含む。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_dirty_levels() {
    let (width, height): (u16, u16) = (kani::any(), kani::any());
    let level = u32::from(kani::any::<u8>() % 16);
    let (left, right, x): (u16, u16, u16) = (kani::any(), kani::any(), kani::any());
    kani::assume(left <= x && x < right && right <= width && height > 0);
    // 段の幅が半分の切り捨てなので、端の画素の行き先は段の外にもなる。
    let at = u32::from(x) >> level;
    let shape = Shape { width: (u32::from(width) >> level).max(1), height: (u32::from(height) >> level).max(1), depth: 1, format: 21, usage: 0, pool: 0, samples: 0 };
    let rect = Rect { left: u32::from(left), top: 0, right: u32::from(right), bottom: u32::from(height) };
    let part = Area { rect, front: 0, back: 1 };
    let Some(made) = level_part(part, level, shape) else { panic!("16 ビットの座標は収まる") };
    assert!((made.front, made.back) == (0, 1));
    let made = made.rect;
    assert!(made.right <= shape.width * 4 && made.bottom <= shape.height);
    assert!(made.left <= made.right);
    assert!(at >= shape.width || (made.left <= at * 4 && at * 4 < made.right));
}

/// 段の数は、最後の段で一番長い辺が初めて 1 になる数まで。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_level_counts() {
    let asked: u32 = kani::any();
    let shape = Shape { format: kani::any(), usage: 0, pool: 0, samples: 0, width: kani::any(), height: kani::any(), depth: kani::any() };
    let longest = shape.width.max(shape.height).max(shape.depth);
    if let Some(levels) = (Form { layout: Layout::Flat, levels: asked, shape }).level_count() {
        assert!((1..=15).contains(&levels));
        assert!(longest >> (levels - 1) >= 1);
        assert!(asked == levels || (asked == 0 && longest >> levels == 0));
    }
}

/// 大きさが 2 の冪のどの絵でも、絵の中の指す所と印の画素は、印の中と絵の中へ写る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_cursor_spots() {
    let side = 1u32 << (kani::any::<u32>() % 14);
    let at: u32 = kani::any();
    let inside = |at: u32, to: u32, from: u32| scaled(at, to, from).is_some_and(|spot| spot < to);
    assert!(at >= side || inside(at, 32, side));
    assert!(at >= 32 || inside(at, side, 32));
}

/// 頂点の処理は丁度一つを選び、D3DCREATE_PUREDEVICE はハードウェアの処理とだけ組める。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_behaviors() {
    let flags: u32 = kani::any();
    let one = (flags & 0xE0).count_ones() == 1;
    let pure = flags & 0x10 != 0;
    let accepted = behavior(flags) == Behavior::Accepted;
    assert_eq!(accepted, one && (!pure || flags & 0x40 != 0));
    assert_eq!(behavior(flags) == Behavior::Refused, !one);
}

/// 受けるビューポートは描く先の中にあり、奥行の他の語は変わらず、近い奥行より前へ遠い奥行を置かない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_views() {
    let words: [u32; 6] = kani::any();
    let size: (u32, u32) = (kani::any(), kani::any());
    let target = Size { width: size.0, height: size.1 };
    let [x, y, width, height, near, far] = words;
    let inside = u64::from(x) + u64::from(width) <= u64::from(size.0) && u64::from(y) + u64::from(height) <= u64::from(size.1);
    let settled = settled_view(words, target);
    assert_eq!(settled.is_some(), inside);
    if let Some(made) = settled {
        assert_eq!((made[0], made[1], made[2], made[3], made[4]), (x, y, width, height, words[4]));
        let (near, far) = (f32::from_bits(near), f32::from_bits(far));
        assert!(made[5] == words[5] || near >= far);
        assert!(!(near < far) || made[5] == words[5]);
    }
}

/// バッファは SCRATCH に置けず、MANAGED は D3DUSAGE_DYNAMIC を受けない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_buffer_usages() {
    let (usage, pool): (u32, u32) = (kani::any(), kani::any());
    if placeable(Asked { usage, pool, length: 0, form: 0, indices: false }) {
        assert!(pool <= 2);
        assert!(usage & 0xFFFF_FC07 == 0);
        assert!(pool != 1 || usage & 0x200 == 0);
    } else {
        assert!(usage != 0 || pool > 2);
    }
}
