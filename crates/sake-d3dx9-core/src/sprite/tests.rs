//! ID3DXSprite の性質。並べ替え、状態の戻し、描く呼び出しの数、作ったものの返し忘れが無いこと。

use proptest::prelude::*;
use sake_cpu::ieee::Mode;
use sake_float::Floats;

use super::calls::begin::{CAPACITY, enter, index_bytes, leave};
use super::calls::flush::flush;
use super::calls::lifetime::{create, destroy, lost, reset};
use super::calls::{Item, Object, RELEASE, bytes_of};
use super::geometry::{Placing, Quad, effective, place};
use super::operation::script::pop;
use super::order::{Key, descending, order};
use super::states::{State, blending, drawing};
use super::{Caps, IDENTITY, Modes, Resources, Sprite, Sprites, WorldView};
use crate::samples::config;

/// Capture と Apply の欄。
const CAPTURE: u32 = 4;
const APPLY: u32 = 5;
/// DrawIndexedPrimitive の欄。
const DRAW: u32 = 82;

fn floats() -> Floats {
    Floats::new(Mode::NEAREST, 0x0C7F)
}

fn world_view() -> impl Strategy<Value = Option<WorldView>> {
    proptest::option::of(any::<bool>().prop_map(|right_handed| WorldView { product: IDENTITY, right_handed }))
}

fn modes() -> impl Strategy<Value = Modes> {
    (0u32..0x200).prop_map(Modes)
}

fn caps() -> impl Strategy<Value = Caps> {
    (any::<u32>(), any::<u32>(), 0u32..32).prop_map(|(filters, comparisons, anisotropy)| Caps { filters, comparisons, anisotropy })
}

fn quad() -> impl Strategy<Value = Quad> {
    (1u32..=3, 1u32..=64, 1u32..=64, 0u8..8).prop_map(|(texture, width, height, depth)| Quad {
        texture,
        size: [width, height],
        position: [0, 0, f32::from(depth).to_bits()],
        color: 0xFFFF_FFFF,
        ..Quad::default()
    })
}

fn sprite(queue: Vec<Quad>, begun: Modes) -> Sprite {
    Sprite {
        references: 1,
        begun: Some(begun),
        queue,
        resources: Resources { indices: 10, vertices: 11, blocks: (20..26).collect() },
        ..Sprite::default()
    }
}

fn targets(items: &[Item], slot: u32) -> Vec<Object> {
    items.iter().filter(|item| item.slot == slot && matches!(item.object, Object::Block(_))).map(|item| item.object).collect()
}

fn releases(items: &[Item]) -> Vec<Object> {
    items.iter().filter(|item| item.slot == RELEASE && matches!(item.object, Object::At(_))).map(|item| item.object).collect()
}

proptest! {
    #![proptest_config(config())]

    /// 並べ替えは番号の並べ替えで、深さの向きどおりに並び、同じ鍵は呼んだ順のまま。
    #[test]
    fn the_order_is_a_stable_permutation(keys in proptest::collection::vec((0u8..4, 1u32..4), 0..20), modes in modes(), view in world_view()) {
        let keys: Vec<Key> = keys.into_iter().map(|(depth, texture)| Key { depth: f32::from(depth).to_bits(), texture }).collect();
        let sorted = order(&keys, modes, view);
        let mut numbers = sorted.clone();
        numbers.sort_unstable();
        let all: Vec<usize> = (0..keys.len()).collect();
        prop_assert_eq!(numbers, all);
        let deep = descending(modes, view);
        for pair in sorted.windows(2) {
            let [a, b] = [pair.first().copied().and_then(|n| keys.get(n).map(|key| (n, *key))), pair.last().copied().and_then(|n| keys.get(n).map(|key| (n, *key)))];
            let (Some((first, a)), Some((second, b))) = (a, b) else { continue };
            let [before, after] = [a.depth, b.depth].map(f32::from_bits);
            match deep {
                Some(true) => prop_assert!(before >= after),
                Some(false) => prop_assert!(before <= after),
                None => {}
            }
            let level = deep.is_none() || a.depth == b.depth;
            if level && modes.any(Modes::BY_TEXTURE) {
                prop_assert!(a.texture >= b.texture);
            }
            if level && (a.texture == b.texture || !modes.any(Modes::BY_TEXTURE)) {
                prop_assert!(first < second);
            }
        }
    }

    /// End が置き戻すのは Begin が覚えたものだけで、全部。
    #[test]
    fn leave_restores_what_enter_saved(modes in modes()) {
        let entered = enter(modes);
        let left = leave(modes);
        prop_assert_eq!(targets(&entered, CAPTURE), targets(&left, APPLY));
        prop_assert_eq!(left.is_empty(), targets(&entered, CAPTURE).is_empty());
    }

    /// 能力の無いミップの線形と検査は使わない。
    #[test]
    fn states_follow_the_capabilities(caps in caps()) {
        let mip = if caps.filters & 0x0002_0000 == 0 { 1 } else { 2 };
        prop_assert!(drawing(caps).contains(&State::Sampler(7, mip)));
        prop_assert!(drawing(caps).contains(&State::Sampler(10, caps.anisotropy)));
        let tested = u32::from(caps.comparisons & 0x10 != 0);
        prop_assert_eq!(blending(caps).first().copied(), Some(State::Render(15, tested)));
    }

    /// 単位行列だけが掛けないものになる。
    #[test]
    fn only_the_identity_is_dropped(at in 0usize..16, word in any::<u32>()) {
        let mut words = IDENTITY;
        if let Some(to) = words.get_mut(at) {
            *to = word;
        }
        prop_assert_eq!(effective(words).is_none(), words == IDENTITY);
    }

    /// 積んだものは一度ずつ描かれて、足した参照は返し、バッファの番号は範囲の中。
    #[test]
    fn a_flush_draws_every_quad_once(queue in proptest::collection::vec(quad(), 0..12), modes in modes(), cursor in 4090u32..=4096) {
        let count = queue.len();
        let mut sprite = sprite(queue, modes);
        sprite.cursor = cursor;
        let placing = Placing { floats: floats(), modes, world_view: None, sized: true };
        let items = flush(&mut sprite, placing);
        let primitives: u32 = items.iter().filter(|item| item.object == Object::Device && item.slot == DRAW).filter_map(|item| match item.args.last() {
            Some(super::calls::Argument::Value(value)) => Some(*value),
            _ => None,
        }).fold(0, u32::saturating_add);
        prop_assert_eq!(usize::try_from(primitives).ok(), count.checked_mul(2));
        let returned = if modes.any(Modes::NO_ADD_REF) { 0 } else { count };
        prop_assert_eq!(releases(&items).len(), returned);
        prop_assert!(sprite.queue.is_empty());
        prop_assert!(sprite.cursor <= CAPACITY);
    }

    /// 四角形の幅と高さは範囲の大きさ。
    #[test]
    fn a_placed_quad_has_the_size_of_its_source(quad in quad()) {
        let placing = Placing { floats: floats(), modes: Modes(0), world_view: None, sized: false };
        let words = place(&quad, placing).words;
        let at = |index: usize| words.get(index).copied().map(f32::from_bits);
        let [width, height] = quad.size.map(|side| u16::try_from(side).ok().map(f32::from));
        prop_assert_eq!(at(12), width);
        prop_assert_eq!(at(7), height);
    }

    /// 壊すときと失うときは、装置の上に作ったものを一度ずつ返して忘れる。
    #[test]
    fn destroying_returns_everything(queue in proptest::collection::vec(quad(), 0..6), modes in modes()) {
        let count = queue.len();
        let mut dropped = sprite(queue.clone(), modes);
        let items = destroy(&mut dropped);
        let textures = if modes.any(Modes::NO_ADD_REF) { 0 } else { count };
        prop_assert_eq!(releases(&items).len(), textures.saturating_add(8));
        prop_assert_eq!(&dropped.resources, &Resources::default());
        let mut unplugged = sprite(queue, modes);
        prop_assert_eq!(releases(&lost(&mut unplugged)).len(), 8);
        prop_assert!(unplugged.begun.is_none() && unplugged.queue.is_empty());
    }

    /// 並べたものは後ろから一つずつ出て、参照の無いスプライトは最後の一つで忘れる。
    #[test]
    fn a_released_sprite_is_forgotten_after_its_last_call(target in 1u32.., object in 1u32..) {
        let mut sprites = Sprites::default();
        let mut script = create(target);
        script.extend(reset());
        script.reverse();
        let calls = script.len();
        sprites.adopt(object, Sprite { script, ..Sprite::default() });
        for left in (0..calls).rev() {
            let popped = pop(&mut sprites, object);
            prop_assert_eq!(popped.and_then(|(method, _)| method.frees), (left == 0).then_some(object));
        }
        prop_assert!(sprites.each.is_empty());
    }

    /// 頂点の番号は四角形ごとに二つの三角形で、語はリトルエンディアン。
    #[test]
    fn indices_make_two_triangles_per_quad(quad in 0u16..4096, word in any::<u32>()) {
        let bytes = index_bytes();
        let at = usize::from(quad).saturating_mul(12);
        let first = quad.wrapping_mul(4);
        let expected: Vec<u8> = [0, 1, 2, 2, 1, 3].into_iter().flat_map(|corner: u16| first.wrapping_add(corner).to_le_bytes()).collect();
        prop_assert_eq!(bytes.get(at..at.saturating_add(12)), Some(expected.as_slice()));
        prop_assert_eq!(bytes_of(&[word]), word.to_le_bytes().to_vec());
    }
}
