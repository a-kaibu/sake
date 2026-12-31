//! 状態の試験。

use super::{Key, Layout, SAMPLERS, STREAMS, State, Values, Words, Z_ENABLE, objects_in};
use proptest::prelude::{Just, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_ordered::BTreeMap;
use sake_raster::geom::Size;

/// 装置の状態を変える操作。
#[derive(Clone, Debug)]
enum Step {
    /// 据える。
    Put(Key, Vec<u32>),
    /// 最初の値に戻す。
    Clear(Key),
    /// ブロックの記録を始める。
    Record,
    /// 記録を終え、その値を捨てる。
    Drop,
}

/// 番号の狭い、オブジェクトを持つ状態と持たない状態。
fn keys() -> impl Strategy<Value = Key> {
    let numbered = (0..SAMPLERS, 0..3u32).prop_flat_map(|(number, state)| prop_oneof![
        Just(Key::Texture(number)), Just(Key::Stream(number)), Just(Key::Frequency(number)), Just(Key::Render(number)), Just(Key::Sampler(number, state)), Just(Key::VertexFloat(number)), Just(Key::Light(number)),
    ]);
    prop_oneof![numbered, Just(Key::Indices), Just(Key::Layout), Just(Key::VertexShader), Just(Key::PixelShader), Just(Key::Viewport), Just(Z_ENABLE)]
}

/// 状態を変える操作。値の語は 0 を多く含む。
fn steps() -> impl Strategy<Value = Vec<Step>> {
    let word = prop_oneof![Just(0), 1..5u32, any::<u32>()];
    let step = prop_oneof![
        6 => (keys(), proptest::collection::vec(word, 1..5)).prop_map(|(key, words)| Step::Put(key, words)),
        2 => keys().prop_map(Step::Clear),
        1 => Just(Step::Record),
        1 => Just(Step::Drop),
    ];
    proptest::collection::vec(step, 0..60)
}

/// 並べ替えた `objects`。
fn sorted(mut objects: Vec<u32>) -> Vec<u32> {
    objects.sort_unstable();
    objects
}

/// 留め `pins` から `object` を一つ外す。
fn unpin(pins: &mut Vec<u32>, object: u32) {
    let at = pins.iter().position(|pinned| *pinned == object).expect("留めていないオブジェクトを外した");
    pins.swap_remove(at);
}

proptest! {
    /// 場面の外の描画は、場面の中で一度でも描いた後だけ受ける。記録の間は答えず、何も覚えない。
    #[test]
    fn drawing_starts_inside_a_scene(steps in proptest::collection::vec((any::<bool>(), proptest::bool::weighted(0.2)), 1..12)) {
        let mut state = State::new(false, Size { width: 640, height: 480 });
        let mut seen = false;
        for (scene, records) in steps {
            state.scene = scene;
            state.recording = records.then(Values::new);
            seen |= scene && !records;
            prop_assert_eq!(state.admit(), (!records).then_some(seen));
        }
    }

    /// 据えたときに留め、[`State::put`] と [`State::clear`] の答えたときに外せば、留めの数はいつも状態の持つオブジェクトの数と同じ。
    /// 記録の間に据えた値は装置の値を変えない。
    #[test]
    fn every_object_put_in_is_given_back_once(steps in steps()) {
        let mut state = State::new(false, Size { width: 640, height: 480 });
        let mut device: BTreeMap<Key, Vec<u32>> = state.values.iter().map(|(key, words)| (*key, words.all().to_vec())).collect();
        let mut pins: Vec<u32> = Vec::new();
        for step in steps {
            match step {
                Step::Put(key, words) => {
                    let value = Words::from(words.as_slice());
                    if let Some(object) = key.held(&value) {
                        pins.push(object);
                    }
                    if state.recording.is_none() {
                        device.insert(key, words);
                    }
                    if let Some(object) = state.put(key, value) {
                        unpin(&mut pins, object);
                    }
                }
                Step::Clear(key) => {
                    device.remove(&key);
                    if let Some(object) = state.clear(key) {
                        unpin(&mut pins, object);
                    }
                    prop_assert_eq!(state.value(key), key.initial());
                }
                Step::Record => {
                    if state.recording.is_none() {
                        state.recording = Some(Values::new());
                    }
                }
                Step::Drop => {
                    for object in objects_in(&state.recording.take().unwrap_or_default()) {
                        unpin(&mut pins, object);
                    }
                }
            }
            prop_assert_eq!(sorted(pins.clone()), sorted(state.held()));
            for (key, words) in &device {
                prop_assert_eq!(state.value(*key), Some(words.as_slice()));
            }
            prop_assert_eq!(state.values.len(), device.len());
        }
    }

    /// 保存した装置の状態は、同じ値で開く。
    #[test]
    fn a_saved_state_opens_with_the_same_values(steps in steps(), depth in any::<bool>()) {
        let mut state = State::new(depth, Size { width: 800, height: 600 });
        for step in steps {
            if let Step::Put(key, words) = step {
                let _object = state.put(key, words.as_slice().into());
            }
        }
        let opened: State = sake_save::read(&sake_save::write(&state)).expect("書いた状態を読める");
        prop_assert_eq!(&opened.values, &state.values);
        prop_assert_eq!(opened.value(Z_ENABLE), state.value(Z_ENABLE));
    }

    /// 設定していない D3DRS_ZENABLE は、深度の面を持つ装置なら 1、持たなければ 0。
    #[test]
    fn depth_testing_starts_on_only_with_a_depth_surface(depth in any::<bool>()) {
        prop_assert_eq!(State::new(depth, Size { width: 4, height: 4 }).word(Z_ENABLE), Some(u32::from(depth)));
    }

    /// 画素だけのブロックと頂点だけのブロックの覚える状態は、全てを覚えるブロックも覚える。他の種類は何も覚えない。
    #[test]
    fn a_full_block_covers_the_partial_ones(key in keys(), other in 4..u32::MAX) {
        prop_assert!(key.covered(1) || !(key.covered(2) || key.covered(3)));
        prop_assert!(!key.covered(0) && !key.covered(other));
    }

    /// 標本・流れ・描画の状態の、装置に無い番号は知らない番号。
    #[test]
    fn known_numbers_end_where_the_hardware_ends(number in prop_oneof![0..300u32, any::<u32>()], state in 0..14u32) {
        let sampled = number < SAMPLERS || (256..261).contains(&number);
        prop_assert_eq!(Key::Texture(number).known(), sampled);
        prop_assert_eq!(Key::Stream(number).known(), number < STREAMS);
        prop_assert!(!Key::Sampler(number, state).known() || sampled);
        prop_assert_eq!(Key::Render(number).known(), sake_num::host_len(number) < super::RENDER_STATES.len());
    }

    /// 頂点の並びは、状態に据えて読むと同じもので返る。
    #[test]
    fn a_bound_layout_reads_back(declaration in any::<u32>(), form in any::<u32>()) {
        for layout in [Layout::Unset, Layout::Form(form), Layout::Declared { declaration, form }] {
            let mut state = State::new(false, Size { width: 1, height: 1 });
            prop_assert_eq!(state.put(Key::Layout, layout.words().as_slice().into()), None);
            prop_assert_eq!(state.layout(), Some(layout));
        }
    }
}
