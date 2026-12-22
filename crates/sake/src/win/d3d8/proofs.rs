//! Direct3D 8 の規則の証明: 版と振る舞いの旗、画素の並び、Lock の旗と範囲、段の数、書き換えた所の段の矩形、色の丸め、シェーダーの語。
//! Windows 実機との照合は guest/d3d8caps.c・d3d8init.c・d3d8state.c・d3d8lock.c・d3d8reset.c の縦断試験。

use super::buffer::placeable;
use super::clear::narrowed;
use super::factory::accepts;
use super::fixed::is_transform;
use super::image::{Area, Manner, Shape, Span, packing, takes_flags};
use super::object::{Kind, Level};
use super::settle::{Behavior, behavior, settled_count};
use super::shading::{code_tail, declaration_tail};
use super::texture::{Form, Layout};
use super::update::level_part;
use super::vtables;
use crate::win::geom::Rect;

/// A8R8G8B8・R5G6B5・DXT1 のどれか。塊の一辺が 1 と 4、塊のバイト数が 2・4・8 の形式を含む。
fn any_format() -> u32 {
    match kani::any::<u8>() % 3 {
        0 => 21,
        1 => 23,
        _ => 0x3154_5844,
    }
}

/// `format` の、任意の大きさの形。
fn any_shape(format: u32) -> Shape {
    Shape { format, usage: 0, pool: 0, samples: 0, width: kani::any(), height: kani::any(), depth: kani::any() }
}

/// Direct3DCreate8 が受ける版は 120・220・221 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_versions() {
    let version: u32 = kani::any();
    assert_eq!(accepts(version), version == 120 || version == 220 || version == 221);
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

/// 裏の面の数は 1 から 3 で、写す出し方では 1。受ける数は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_back_counts() {
    let (asked, swap): (u32, u32) = (kani::any(), kani::any());
    let Some(count) = settled_count(asked, swap) else {
        assert!(swap == 0 || swap > 4);
        return;
    };
    let most = if swap <= 2 { 3 } else { 1 };
    assert!((1..=most).contains(&count));
    assert!(!(1..=most).contains(&asked) || count == asked);
    assert!(asked <= most || count == most);
}

/// 種類の表は、方法の実装と同じインターフェイスの物。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_kind_interfaces() {
    let level = Level { texture: kani::any(), index: kani::any() };
    assert!(core::ptr::eq(Kind::Factory.interface(), &vtables::IDIRECT3D8));
    assert!(core::ptr::eq(Kind::Level(level).interface(), &vtables::IDIRECT3DSURFACE8));
    assert!(core::ptr::eq(Kind::Volume(level).interface(), &vtables::IDIRECT3DVOLUME8));
}

/// 種類の見分けの GUID は、面と立体の段と工場で重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_kind_identities() {
    let level = Level { texture: kani::any(), index: kani::any() };
    let [factory] = Kind::Factory.identities() else { panic!("工場の GUID は一つ") };
    let [surface] = Kind::Level(level).identities() else { panic!("面の GUID は一つ") };
    let [volume] = Kind::Volume(level).identities() else { panic!("立体の段の GUID は一つ") };
    assert!(factory[0] != surface[0] && surface[0] != volume[0] && volume[0] != factory[0]);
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

/// 独りの面は書き捨てと上書きしない旗を受けず、DEFAULT のテクスチャは D3DLOCK_READONLY と D3DLOCK_DISCARD を一緒に受けない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_lock_flags() {
    let (pool, flags): (u32, u32) = (kani::any(), kani::any());
    let known = [0x10, 0x800, 0x8000, 0x1000, 0x2000];
    let plain = flags & !(known[0] | known[1] | known[2]) == 0;
    assert_eq!(takes_flags(Manner::Strict, pool, flags), plain);
    assert!(pool == 0 || takes_flags(Manner::Loose, pool, flags));
    assert_eq!(takes_flags(Manner::Boxed, pool, flags), if pool == 0 { takes_flags(Manner::Loose, 0, flags) } else { plain });
    if takes_flags(Manner::Loose, 0, flags) {
        assert!(flags & !(known[0] | known[1] | known[2] | known[3] | known[4]) == 0);
        assert!(flags & 0x2010 != 0x2010);
        assert!(flags & 0x1000 == 0 || flags & 0x2000 != 0);
    }
}

/// 収まる範囲は、空でなく、面の中にあり、左上が塊の境にある。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_spans() {
    let format = any_format();
    let shape = any_shape(format);
    let rect = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let span = Span { rect, front: kani::any(), back: kani::any() };
    if span.fits(shape) {
        assert!(0 <= rect.left && rect.left < rect.right && i64::from(rect.right) <= i64::from(shape.width));
        assert!(0 <= rect.top && rect.top < rect.bottom && i64::from(rect.bottom) <= i64::from(shape.height));
        assert!(0 <= span.front && span.front < span.back && i64::from(span.back) <= i64::from(shape.depth));
        assert!(format != 0x3154_5844 || (rect.left % 4 == 0 && rect.top % 4 == 0));
    }
}

/// 段の数は、最後の段で一番長い辺が初めて 1 になる数まで。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_level_counts() {
    let asked: u32 = kani::any();
    let shape = any_shape(any_format());
    let longest = shape.width.max(shape.height).max(shape.depth);
    if let Some(levels) = (Form { layout: Layout::Flat, levels: asked, shape }).level_count() {
        assert!((1..=15).contains(&levels));
        assert!(longest >> (levels - 1) >= 1);
        assert!(asked == levels || (asked == 0 && longest >> levels == 0));
    }
}

/// バッファは SCRATCH に置けず、MANAGED は D3DUSAGE_DYNAMIC を受けない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_buffer_usages() {
    let (usage, pool): (u32, u32) = (kani::any(), kani::any());
    if placeable(usage, pool) {
        assert!(pool <= 2);
        assert!(usage & 0xFFFF_FC07 == 0);
        assert!(pool != 1 || usage & 0x200 == 0);
    } else {
        assert!(usage != 0 || pool > 2);
    }
}

/// 変換の番号は、見る・映す・テクスチャの八つ・世界の 256 個。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_transforms() {
    let state: u32 = kani::any();
    let world = state.checked_sub(256).is_some_and(|index| index < 256);
    let texture = state.checked_sub(16).is_some_and(|stage| stage < 8);
    assert_eq!(is_transform(state), state == 2 || state == 3 || world || texture);
}

/// 丸めた段と元の比の差は半分の刻みまで。両端は両端へ行く。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_clear_channels() {
    let channel: u8 = kani::any();
    let bits: u32 = kani::any();
    kani::assume((1..=6).contains(&bits));
    let most = (1u32 << bits) - 1;
    let made = narrowed(channel, bits);
    assert!(made <= most);
    let (exact, back) = (u32::from(channel) * most, made * 255);
    assert!(exact.abs_diff(back) <= 127);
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
    let shape = Shape { width: (u32::from(width) >> level).max(1), height: (u32::from(height) >> level).max(1), depth: 1, ..any_shape(21) };
    let rect = Rect { left: u32::from(left), top: 0, right: u32::from(right), bottom: u32::from(height) };
    let part = Area { rect, front: 0, back: 1 };
    let Some(made) = level_part(part, level, shape) else { panic!("16 ビットの座標は収まる") };
    assert!((made.front, made.back) == (0, 1));
    let made = made.rect;
    assert!(made.right <= shape.width * 4 && made.bottom <= shape.height);
    assert!(made.left <= made.right);
    assert!(at >= shape.width || (made.left <= at * 4 && at * 4 < made.right));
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
