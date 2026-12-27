//! 状態のブロックの性質。でたらめに据えた装置で作り、装置を変えてから適用し、戻る状態と戻らない状態を確かめる。

use crate::d3d9::block::Made;
use sake_raster::geom::Size;
use super::{Block, Change};
use crate::d3d9::state::{Key, State, Values, Words};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_ordered::BTreeSet;

/// 据えるか、最初の値に戻すこと。
type Step = (Key, Option<[u32; 4]>);

/// 種類の覆うものと覆わないもの、読めるものと読めないもの、写す元の違うものを含む状態。
fn keys() -> impl Strategy<Value = Key> {
    prop_oneof![
        3 => (0..32u32).prop_map(Key::Render),
        2 => (0..3u32, 0..34u32).prop_map(|(stage, state)| Key::Stage(stage, state)),
        2 => (0..3u32, 0..15u32).prop_map(|(sampler, state)| Key::Sampler(sampler, state)),
        3 => prop_oneof![0..4u32, 126..132u32].prop_map(Key::VertexFloat),
        3 => prop_oneof![0..4u32, 126..132u32].prop_map(Key::PixelFloat),
        2 => (0..3u32).prop_map(Key::Stream),
        1 => (0..3u32).prop_map(Key::Frequency),
        1 => (0..3u32).prop_map(Key::Texture),
        1 => (0..3u32).prop_map(Key::Light),
        1 => (0..3u32).prop_map(Key::LightOn),
        1 => prop_oneof![Just(Key::Viewport), Just(Key::Layout), Just(Key::Indices), Just(Key::VertexShader), Just(Key::PixelShader), Just(Key::Material), Just(Key::Palette)],
    ]
}

/// 装置の状態を変える操作。視野と光は、据えると最初の値に戻らない。
fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = (keys(), proptest::option::weighted(0.7, any::<[u32; 4]>())).prop_map(|(key, words)| {
        let lasting = matches!(key, Key::Viewport | Key::Light(_) | Key::LightOn(_));
        (key, if lasting { Some(words.unwrap_or_default()) } else { words })
    });
    vec(step, 0..60)
}

/// 頂点の流れは三つの語、他は四つの語。
fn value(key: Key, words: [u32; 4]) -> Words {
    match (key, words) {
        (Key::Stream(_), [buffer, offset, stride, _]) => [buffer, offset, stride].as_slice().into(),
        _ => words.as_slice().into(),
    }
}

fn change(state: &mut State, steps: &[Step]) {
    for (key, words) in steps {
        let _object = match words {
            Some(words) => state.put(*key, value(*key, *words)),
            None => state.clear(*key),
        };
    }
}

fn apply(state: &mut State, block: &Block) {
    for change in block.applied(state) {
        let _object = match change {
            Change::Set(key, words) => state.put(key, words),
            Change::Clear(key) => state.clear(key),
        };
    }
}

/// 流れの始まりを 0 にした値。
fn from_start(key: Key, words: Option<&[u32]>) -> Option<Vec<u32>> {
    match (key, words?) {
        (Key::Stream(_), [buffer, _, stride]) => Some(vec![*buffer, 0, *stride]),
        (_, words) => Some(words.to_vec()),
    }
}

/// 適用しても、装置に据えたまま残る状態か (読めない番号と、作った時に無かった光)。
fn stays(key: Key) -> bool {
    !key.readable() || matches!(key, Key::Light(_) | Key::LightOn(_))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 種類で作ったブロックの適用は、覆う状態を作った時の値へ戻し、覆わない状態に触れない。
    #[test]
    fn applying_brings_back_what_was_captured(kind in 0..4u32, first in steps(), later in steps(), again in any::<bool>()) {
        let mut state = State::new(true, Size { width: 640, height: 480 });
        change(&mut state, &first);
        let old = state.values.clone();
        let mut block = Block::new(Made { device: 7, kind }, &state);
        if again {
            block.values = block.captured(&state);
        }
        change(&mut state, &later);
        let before = state.values.clone();
        apply(&mut state, &block);
        let every: BTreeSet<Key> = [&old, &before, &state.values].into_iter().flat_map(Values::keys).copied().collect();
        for key in every {
            let now = state.values.get(&key).map(Words::all);
            let source = if again { key } else { key.first_source() };
            if !key.covered(kind) {
                prop_assert_eq!(now, before.get(&key).map(Words::all), "{:?} は覆わない", key);
            } else if let Some(words) = old.get(&source) {
                prop_assert_eq!(now.map(<[u32]>::to_vec), from_start(key, Some(words.all())), "{:?} が戻らない", key);
            } else if stays(key) {
                prop_assert_eq!(now, before.get(&key).map(Words::all), "{:?} は残る", key);
            } else {
                prop_assert_eq!(now, None, "{:?} が最初の値に戻らない", key);
            }
        }
    }

    /// 記録したブロックは、触った状態だけを戻す。取り直すと、その状態の今の値を覚える。
    #[test]
    fn a_recorded_block_touches_only_what_was_recorded(first in steps(), touched in steps(), later in steps()) {
        let mut state = State::new(true, Size { width: 640, height: 480 });
        change(&mut state, &first);
        let unrecorded = state.values.clone();
        state.recording = Some(Values::new());
        let sets: Vec<Step> = touched.into_iter().filter(|(_, words)| words.is_some()).collect();
        change(&mut state, &sets);
        prop_assert_eq!(&state.values, &unrecorded, "記録中は装置に効かない");
        let mut block = Block::recorded(7, state.recording.take().expect("記録していた"));
        prop_assert_eq!(block.values.keys().copied().collect::<BTreeSet<Key>>(), sets.iter().map(|(key, _)| *key).collect());

        let captured = block.captured(&state);
        for (key, words) in &captured {
            let expected = from_start(*key, state.value(*key)).unwrap_or_else(|| block.values.get(key).unwrap().all().to_vec());
            prop_assert_eq!(words.all(), expected.as_slice(), "{:?} を取り直していない", key);
        }
        prop_assert!(captured.keys().eq(block.values.keys()));

        block.values = captured;
        change(&mut state, &later);
        let before = state.values.clone();
        apply(&mut state, &block);
        for key in before.keys().chain(state.values.keys()) {
            let expected = block.values.get(key).or_else(|| before.get(key));
            prop_assert_eq!(state.values.get(key), expected, "{:?}", key);
        }
    }

    /// 保存したブロックは、同じ変更を適用する。
    #[test]
    fn a_saved_block_applies_the_same_changes(kind in 0..4u32, first in steps(), later in steps()) {
        let mut state = State::new(true, Size { width: 640, height: 480 });
        change(&mut state, &first);
        let block = Block::new(Made { device: 7, kind }, &state);
        let opened: Block = sake_save::read(&sake_save::write(&block)).expect("書いたブロックを読める");
        change(&mut state, &later);
        prop_assert_eq!(opened.applied(&state), block.applied(&state));
    }
}
