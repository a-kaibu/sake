//! 装置の状態の性質と、状態を変える操作の並び (塊の試験も使う)。

use super::{Key, Setup, State, Values};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_ordered::BTreeSet;

/// 状態へ値を据えること。
pub(crate) type Step = (Key, Vec<u32>);

/// 深度の面もソフトウェアの処理も無い 640x480 の装置。
pub(crate) const PLAIN: Setup = Setup { width: 640, height: 480, depth: false, software: false };

/// 種類の覆うものと覆わないもの、初めの値のあるものと無いもの、オブジェクトを持つものを含む状態。
fn keys() -> impl Strategy<Value = Key> {
    prop_oneof![
        4 => (0..256u32).prop_map(Key::Render),
        3 => (0..3u32, 0..30u32).prop_map(|(stage, state)| Key::Stage(stage, state)),
        1 => (0..4u32).prop_map(Key::Transform),
        2 => (0..3u32).prop_map(Key::Light),
        2 => (0..3u32).prop_map(Key::LightOn),
        1 => (0..3u32).prop_map(Key::Plane),
        2 => (0..3u32).prop_map(Key::Texture),
        2 => (0..3u32).prop_map(Key::Stream),
        1 => (0..3u32).prop_map(Key::VertexConstant),
        1 => (0..3u32).prop_map(Key::PixelConstant),
        2 => prop_oneof![Just(Key::Viewport), Just(Key::Indices), Just(Key::VertexShader), Just(Key::PixelShader), Just(Key::Material), Just(Key::Palette)],
    ]
}

/// 装置の状態を変える操作の並び。
pub(crate) fn steps() -> impl Strategy<Value = Vec<Step>> {
    vec((keys(), vec(prop_oneof![Just(0u32), any::<u32>()], 1..4)), 0..60)
}

/// `steps` を順に据える。
pub(crate) fn change(state: &mut State, steps: &[Step]) {
    for (key, words) in steps {
        let _before = state.put(*key, words.clone());
    }
}

/// `values` の全ての番号と値を、番号の順に並べたもの。
fn sorted<'v>(values: impl Iterator<Item = (&'v Key, &'v Vec<u32>)>) -> Vec<(Key, Vec<u32>)> {
    let mut all: Vec<_> = values.map(|(key, words)| (*key, words.clone())).collect();
    all.sort();
    all
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 据えると前の値が返り、記録中は装置の値が変わらず、記録した塊に最後の値が残る。
    #[test]
    fn recording_leaves_the_device_alone(first in steps(), touched in steps()) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &first);
        let before = state.values.clone();
        state.recording = Some(Values::new());
        let mut model = Values::new();
        for (key, words) in touched {
            prop_assert_eq!(state.put(key, words.clone()), model.insert(key, words));
        }
        prop_assert_eq!(&state.values, &before);
        prop_assert_eq!(state.recording, Some(model));
    }

    /// Reset は、据えた値と記録中の値のどれも失わない。残る値は切り取りの面と画素シェーダーの定数だけ。
    #[test]
    fn a_reset_loses_no_object(first in steps(), touched in proptest::option::of(steps())) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &first);
        if let Some(touched) = touched {
            state.recording = Some(Values::new());
            change(&mut state, &touched);
        }
        let all = sorted(state.values.iter().chain(state.recording.iter().flatten()));
        let stripped = state.strip();
        prop_assert!(stripped.kept.keys().all(|key| matches!(key, Key::Plane(_) | Key::PixelConstant(_))));
        prop_assert_eq!(sorted(stripped.kept.iter().chain(stripped.dropped.iter().map(|(key, words)| (key, words)))), all);
    }

    /// 点いている光は、最後に 0 でない値を据えた光だけで、小さい番号から並ぶ。
    #[test]
    fn lit_lamps_are_the_ones_left_on(steps in vec((0..5u32, any::<bool>()), 0..20)) {
        let mut state = State::default();
        let mut on = BTreeSet::new();
        for (lamp, lit) in steps {
            let _before = state.put(Key::LightOn(lamp), vec![u32::from(lit)]);
            if lit { on.insert(lamp); } else { on.remove(&lamp); }
        }
        prop_assert_eq!(state.lit(), on.into_iter().collect::<Vec<u32>>());
    }

    /// 作った直後の状態は、残した値と視野と二つの描画の状態の他は初めの値。
    #[test]
    fn a_new_device_differs_only_where_its_setup_says(width: u32, height: u32, depth: bool, software: bool) {
        let state = State::new(Values::from([(Key::Plane(2), vec![1, 2, 3, 4])]), Setup { width, height, depth, software });
        prop_assert_eq!((state.word(Key::Viewport, 2), state.word(Key::Viewport, 3)), (width, height));
        prop_assert_eq!((state.word(Key::Render(7), 0), state.word(Key::Render(153), 0)), (u32::from(depth), u32::from(software)));
        prop_assert_eq!(state.value(Key::Plane(2)), Some([1, 2, 3, 4].as_slice()));
        let settled = [Key::Plane(2), Key::Viewport].into_iter().chain(depth.then_some(Key::Render(7))).chain(software.then_some(Key::Render(153)));
        prop_assert_eq!(state.values.keys().copied().collect::<BTreeSet<Key>>(), settled.collect());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Reset の後も残るのは、切り取りの面と画素シェーダーの定数だけ。
    #[test]
    fn only_planes_and_pixel_constants_survive(key in keys()) {
        prop_assert_eq!(key.survives(), matches!(key, Key::Plane(_) | Key::PixelConstant(_)));
        let mut state = State::new(Values::new(), PLAIN);
        let _before = state.put(key, vec![1]);
        prop_assert_eq!(state.strip().kept.contains_key(&key), key.survives());
    }
}
