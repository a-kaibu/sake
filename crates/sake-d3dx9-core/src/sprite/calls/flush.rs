//! 積んだものを描く呼び出しの列。

use sake_num::{Absent, OrAbsent as _};
use super::begin::{CAPACITY, STRIDE, set_declaration};
use super::{After, Argument, Item, Object, RELEASE, bytes_of};
use crate::sprite::geometry::{Placed, Placing, Quad, place};
use crate::sprite::order::{Key, order};
use crate::sprite::{Modes, Sprite};

/// D3DLOCK_DISCARD と D3DLOCK_NOOVERWRITE。
const DISCARD: u32 = 0x2000;
const NO_OVERWRITE: u32 = 0x1000;

/// 続けて同じテクスチャのものを `room` 個まで一度に描く呼び出し。
fn chunk(cursor: u32, quads: &[(&Quad, Placed)], modes: Modes) -> Vec<Item> {
    let count = sake_num::len32(quads.len()).absent(Absent::OutOfRange, 0);
    let flags = if cursor == 0 { DISCARD } else { NO_OVERWRITE };
    let value = Argument::Value;
    let bytes: Vec<u8> = quads.iter().flat_map(|(_, placed)| bytes_of(&placed.words)).collect();
    let mut items = vec![Item::then(Object::Vertices, 11, vec![value(0), value(0), Argument::Block(vec![0; 4]), value(flags)], After::VertexLocked { offset: cursor.saturating_mul(STRIDE.saturating_mul(4)), bytes })];
    if !modes.any(Modes::NO_ADD_REF) {
        items.extend(quads.iter().map(|(quad, _)| Item::values(Object::At(quad.texture), RELEASE, &[])));
    }
    items.push(Item::values(Object::Vertices, 12, &[]));
    let six = cursor.saturating_mul(6);
    items.push(Item::values(Object::Device, 82, &[4, 0, cursor.saturating_mul(4), count.saturating_mul(4), six, count.saturating_mul(2)]));
    items
}

/// 積んだものを並べ替えて描く呼び出しの列。積んだものは空になる。
pub fn flush(sprite: &mut Sprite, placing: Placing) -> Vec<Item> {
    let mut items = vec![
        set_declaration(),
        Item::then(Object::Device, 104, vec![Argument::Of(Object::Indices)], After::Nothing),
        Item::then(Object::Device, 100, vec![Argument::Value(0), Argument::Of(Object::Vertices), Argument::Value(0), Argument::Value(STRIDE)], After::Nothing),
    ];
    let queue = core::mem::take(&mut sprite.queue);
    sprite.described = None;
    let placed: Vec<Placed> = queue.iter().map(|quad| place(quad, placing)).collect();
    let keys: Vec<Key> = queue.iter().zip(&placed).map(|(quad, placed)| Key { depth: placed.depth.bits(), texture: quad.texture }).collect();
    let sorted: Vec<(&Quad, Placed)> = order(&keys, placing.modes, placing.world_view).into_iter().filter_map(|number| Some((queue.get(number)?, *placed.get(number)?))).collect();
    for run in sorted.chunk_by(|(left, _), (right, _)| left.texture == right.texture) {
        let Some((first, _)) = run.first() else { continue };
        items.push(Item::then(Object::Device, 65, vec![Argument::Value(0), Argument::Of(Object::At(first.texture))], After::Nothing));
        let mut rest = run;
        while !rest.is_empty() {
            if sprite.cursor >= CAPACITY {
                sprite.cursor = 0;
            }
            let room = sake_num::host_len(CAPACITY.saturating_sub(sprite.cursor));
            let (now, later) = rest.split_at_checked(room).absent(Absent::PastEnd, (rest, [].as_slice()));
            items.extend(chunk(sprite.cursor, now, placing.modes));
            sprite.cursor = sprite.cursor.saturating_add(sake_num::len32(now.len()).absent(Absent::OutOfRange, 0));
            rest = later;
        }
    }
    items
}
