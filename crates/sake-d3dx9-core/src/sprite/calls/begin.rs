//! Begin と End の呼び出しの列。
//!
//! 状態ブロックは、装置の状態、透過の状態、変換の行列の三つの組で、組は変わる前の状態を覚えるものと描き方を置くものからなる。

use super::{After, Argument, Item, Object, bytes_of};
use crate::sprite::states::{State, blending, drawing};
use crate::sprite::{Caps, IDENTITY, Modes, Resources};

/// D3DTS_WORLD、VIEW、PROJECTION。
const WORLD: u32 = 256;
const VIEW: u32 = 2;
const PROJECTION: u32 = 3;

/// 頂点の番号のバッファに入る四角形の数。
pub const CAPACITY: u32 = 4096;
/// 頂点一つのバイト数。
pub const STRIDE: u32 = 24;

const fn value(word: u32) -> Argument {
    Argument::Value(word)
}

fn device(slot: u32, values: &[u32]) -> Item {
    Item::values(Object::Device, slot, values)
}

fn state(state: State) -> Item {
    match state {
        State::Render(kind, value) => device(57, &[kind, value]),
        State::Stage(stage, kind, value) => device(67, &[stage, kind, value]),
        State::Sampler(kind, value) => device(69, &[0, kind, value]),
        State::Patches => device(79, &[0]),
    }
}

/// SetTransform。
#[must_use]
pub(crate) fn set_transform(kind: u32, matrix: &[u32; 16]) -> Item {
    Item::then(Object::Device, 44, vec![Argument::Value(kind), Argument::Block(bytes_of(matrix))], After::Nothing)
}

/// SetVertexDeclaration。
#[must_use]
pub(crate) fn set_declaration() -> Item {
    Item::then(Object::Device, 87, vec![Argument::Of(Object::Declaration)], After::Nothing)
}

/// 一つの状態ブロックに `body` を記録する。
fn recorded(body: Vec<Item>) -> Vec<Item> {
    let mut items = vec![device(60, &[])];
    items.extend(body);
    items.push(Item::then(Object::Device, 61, vec![Argument::Block(vec![0; 4])], After::Recorded));
    items
}

/// 装置の状態を置く呼び出し。
fn device_states(caps: Caps) -> Vec<Item> {
    let mut items = vec![set_declaration(), device(92, &[0]), device(107, &[0])];
    items.extend(drawing(caps).into_iter().map(state));
    items
}

/// 六つの状態ブロックを作る呼び出しの列。
fn record(caps: Caps) -> Vec<Item> {
    let mut saved = device_states(caps);
    saved.extend([set_declaration(), device(104, &[0]), device(100, &[0, 0, 0, 0]), device(65, &[0, 0])]);
    let blended = || blending(caps).into_iter().map(state).collect::<Vec<_>>();
    let moved = |kinds: &[u32]| kinds.iter().map(|kind| set_transform(*kind, &IDENTITY)).collect::<Vec<_>>();
    let mut items = recorded(saved);
    items.extend(recorded(device_states(caps)));
    items.extend(recorded(blended()));
    items.extend(recorded(blended()));
    items.extend(recorded(moved(&[WORLD, VIEW, PROJECTION])));
    items.extend(recorded(moved(&[WORLD, VIEW])));
    items
}

/// 無い方のバッファを作る呼び出しの列。頂点のバッファを作るときは、状態ブロックも記録し直す。
///
/// # 契約
/// - 後: 覚えている番号のバッファは作らない
#[must_use]
pub(crate) fn resources(caps: Caps, held: &Resources) -> Vec<Item> {
    let out = || Argument::Block(vec![0; 4]);
    let index_bytes = CAPACITY.saturating_mul(12);
    let vertex_bytes = CAPACITY.saturating_mul(STRIDE.saturating_mul(4));
    let mut items = Vec::new();
    if held.indices == 0 {
        items.extend([
            Item::then(Object::Device, 27, vec![value(index_bytes), value(8), value(101), value(0), out(), value(0)], After::IndexBuffer),
            Item::then(Object::Indices, 11, vec![value(0), value(0), out(), value(0)], After::IndexLocked),
            Item::values(Object::Indices, 12, &[]),
        ]);
    }
    if held.vertices == 0 {
        items.push(Item::then(Object::Device, 26, vec![value(vertex_bytes), value(0x208), value(0), value(0), out(), value(0)], After::VertexBuffer));
        items.extend(record(caps));
    }
    items
}

/// 頂点の番号のバッファの中身。四角形ごとに二つの三角形。
///
/// # 契約
/// - 後: `4n, 4n+1, 4n+2, 4n+2, 4n+1, 4n+3` の並び
#[must_use]
pub fn index_bytes() -> Vec<u8> {
    let quad = |number: u16| {
        let first = number.wrapping_mul(4);
        [0, 1, 2, 2, 1, 3].into_iter().flat_map(move |corner: u16| first.wrapping_add(corner).to_le_bytes())
    };
    (0..4096).flat_map(quad).collect()
}

/// 旗 `modes` で使う状態ブロックの組の番号。
fn pairs(modes: Modes) -> impl Iterator<Item = u32> {
    [(0, !modes.any(Modes::KEEP_STATES)), (2, modes.any(Modes::ALPHA_BLEND)), (4, !modes.any(Modes::OBJECT_SPACE) || modes.any(Modes::BILLBOARD))].into_iter().filter_map(|(first, used)| used.then_some(first))
}

/// Begin の、状態を覚えて描き方を置く呼び出しの列。
#[must_use]
pub fn enter(modes: Modes) -> Vec<Item> {
    let mut items = Vec::new();
    for first in pairs(modes) {
        if !modes.any(Modes::KEEP_NOTHING) {
            items.push(Item::values(Object::Block(first), 4, &[]));
        }
        items.push(Item::values(Object::Block(first.saturating_add(1)), 5, &[]));
    }
    if !modes.any(Modes::OBJECT_SPACE | Modes::BILLBOARD) {
        items.push(Item::then(Object::Device, 48, vec![Argument::Block(vec![0; 24])], After::Viewport));
    }
    items
}

/// End の、覚えた状態を戻す呼び出しの列。
#[must_use]
pub fn leave(modes: Modes) -> Vec<Item> {
    if modes.any(Modes::KEEP_NOTHING) {
        return Vec::new();
    }
    pairs(modes).map(|first| Item::values(Object::Block(first), 5, &[])).collect()
}

/// ビューポートの画素の座標の射影の呼び出し。
#[must_use]
pub(crate) fn projection(matrix: &[u32; 16]) -> Item {
    set_transform(PROJECTION, matrix)
}
