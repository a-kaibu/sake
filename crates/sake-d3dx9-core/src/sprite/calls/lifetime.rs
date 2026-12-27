//! 作る、装置を失う、戻る、壊す。

use super::{ADD_REF, After, Argument, Item, Object, RELEASE, bytes_of};
use crate::sprite::{Modes, Sprite};

/// POSITION (float3)、COLOR (D3DCOLOR)、TEXCOORD (float2) と終わりの印の D3DVERTEXELEMENT9。
const ELEMENTS: [u32; 8] = [0x0000_0000, 0x0000_0002, 0x000C_0000, 0x000A_0004, 0x0010_0000, 0x0005_0001, 0x0000_00FF, 0x0000_0011];

/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = 304;

fn out(len: usize) -> Argument {
    Argument::Block(vec![0; len])
}

/// 描く先の形式で、後の画素の混ぜ合わせができるかを聞く呼び出しの列。
fn format_check() -> [Item; 3] {
    [
        Item::then(Object::Device, 38, vec![Argument::Value(0), out(4)], After::Target),
        Item::then(Object::Surface, 12, vec![out(32)], After::TargetFormat),
        Item::then(Object::Device, 8, vec![Argument::Value(0), out(16)], After::DisplayFormat),
    ]
}

/// D3DXCreateSprite の呼び出しの列。番地は `target` に書く。
#[must_use]
pub fn create(target: u32) -> Vec<Item> {
    made(After::Publish(target))
}

/// ID3DXFont が自分のスプライトを作る呼び出しの列。番地はどこにも書かない。
#[must_use]
pub fn create_owned() -> Vec<Item> {
    made(After::Nothing)
}

/// 作る呼び出しの列。最後の呼び出しの後に `after`。
fn made(after: After) -> Vec<Item> {
    let mut items = vec![
        Item::values(Object::Device, ADD_REF, &[]),
        Item::then(Object::Device, 6, vec![out(4)], After::Factory),
        Item::then(Object::Device, 86, vec![Argument::Block(bytes_of(&ELEMENTS)), out(4)], After::Declaration),
        Item::then(Object::Device, 7, vec![out(CAPS_BYTES)], After::Caps),
        Item::then(Object::Device, 9, vec![out(16)], After::Creation),
    ];
    items.extend(format_check());
    items.push(Item::then(Object::Surface, RELEASE, Vec::new(), after));
    items
}

/// OnResetDevice の呼び出しの列。
#[must_use]
pub fn reset() -> Vec<Item> {
    let mut items = Vec::from(format_check());
    items.push(Item::values(Object::Surface, RELEASE, &[]));
    items
}

/// 番地 `address` の Release。
fn release(address: u32) -> Item {
    Item::values(Object::At(address), RELEASE, &[])
}

/// 装置の上に作ったものを忘れて、返す呼び出しの列を作る。状態ブロックは組ごとに置くものが先。
fn resources(sprite: &mut Sprite) -> Vec<Item> {
    let made = core::mem::take(&mut sprite.resources);
    let mut items = Vec::new();
    for address in [made.indices, made.vertices] {
        if address != 0 {
            items.push(release(address));
        }
    }
    for number in [1_usize, 0, 3, 2, 5, 4] {
        if let Some(address) = made.blocks.get(number) {
            items.push(release(*address));
        }
    }
    items
}

/// OnLostDevice の呼び出しの列。積んだものは捨て、テクスチャは返さない。
pub fn lost(sprite: &mut Sprite) -> Vec<Item> {
    sprite.begun = None;
    sprite.queue.clear();
    sprite.described = None;
    sprite.cursor = 0;
    resources(sprite)
}

/// 最後の Release の呼び出しの列。
#[must_use]
pub fn destroy(sprite: &mut Sprite) -> Vec<Item> {
    let held = !sprite.begun.is_some_and(|modes| modes.any(Modes::NO_ADD_REF));
    let mut items = Vec::new();
    if held {
        for quad in &sprite.queue {
            items.push(release(quad.texture));
        }
    }
    items.push(Item::values(Object::Factory, RELEASE, &[]));
    items.push(Item::values(Object::Device, RELEASE, &[]));
    items.push(Item::values(Object::Declaration, RELEASE, &[]));
    items.extend(resources(sprite));
    items
}
