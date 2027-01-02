use super::{Modes, Shape, State};
use proptest::prelude::*;
use sake_vector::form::Format;

/// 知る値と、その境と、整数の端が混ざる番号。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0..6_u32, Just(u32::MAX), any::<u32>()]
}

fn state() -> impl Strategy<Value = State> {
    (0..2_u32, 0..4_u32, any::<[u32; 4]>(), any::<[u32; 6]>()).prop_map(|(smoothing, text, tags, matrix)| State { smoothing, text, tags, matrix })
}

/// 状態を変える呼び出し。
#[derive(Clone, Debug)]
enum Call {
    Smooth(u32),
    Letter(u32),
    Restore([u32; 12]),
}

fn call() -> impl Strategy<Value = Call> {
    let words = (number(), number(), any::<[u32; 4]>(), any::<[u32; 6]>()).prop_map(|(s, t, g, m)| State { smoothing: s, text: t, tags: g, matrix: m }.words());
    prop_oneof![number().prop_map(Call::Smooth), number().prop_map(Call::Letter), words.prop_map(Call::Restore)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn words_hold_the_whole_state(words in any::<[u32; 12]>()) {
        prop_assert_eq!(State::new(words).words(), words);
    }

    /// 呼び出しの列を当てた状態は、知る番号だけを順に覚えた小さなモデルと同じ。
    #[test]
    fn a_state_keeps_the_last_known_modes(start in state(), calls in prop::collection::vec(call(), 0..12)) {
        let (mut held, mut model) = (start, start);
        for call in calls {
            match call {
                Call::Smooth(mode) => {
                    held = held.smoothed(mode);
                    if [0, 1].contains(&mode) { model.smoothing = mode; }
                }
                Call::Letter(mode) => {
                    held = held.lettered(mode);
                    if [0, 1, 2, 3].contains(&mode) { model.text = mode; }
                }
                Call::Restore(words) => {
                    held = held.restored(State::new(words));
                    let [smoothing, text, a, b, c, d, matrix @ ..] = words;
                    if [0, 1].contains(&smoothing) { model.smoothing = smoothing; }
                    if [0, 1, 2, 3].contains(&text) { model.text = text; }
                    model.tags = [a, b, c, d];
                    model.matrix = matrix;
                }
            }
            prop_assert_eq!(held, model);
        }
    }

    /// 混ぜ方と長さの単位も、知る番号だけを覚える。
    #[test]
    fn modes_keep_the_last_known_numbers(calls in prop::collection::vec((any::<bool>(), number()), 0..12)) {
        let (mut held, mut model) = (Modes::PLAIN, [0, 0]);
        for (blend, mode) in calls {
            if blend {
                held = held.blending(mode);
                if (0..=4).contains(&mode) { model[0] = mode; }
            } else {
                held = held.measuring(mode);
                if (0..=1).contains(&mode) { model[1] = mode; }
            }
            prop_assert_eq!(held.numbers(), model);
        }
    }

    /// 合う頼みは、項ごとに「頼まない」か「持つ値」を選んだものだけ。
    #[test]
    fn support_is_asking_for_nothing_else(kind in 0..3_u32, code in number(), alpha in number(), asked in [number(), number(), number()], usages in (0..4_u32, 0..4_u32)) {
        let held = Shape { kind, format: Format { code, alpha }, usage: usages.0 };
        let shape = |[kind, code, alpha]: [u32; 3]| Shape { kind, format: Format { code, alpha }, usage: usages.1 & usages.0 };
        let shown = if kind == 0 { 2 } else { kind };
        let fits = [[0, shown], [0, code], [0, alpha]];
        let expected = asked.iter().zip(fits).all(|(one, fits)| fits.contains(one));
        prop_assert_eq!(held.supports(shape(asked)), expected);
        let [a, b, c] = asked.map(|one| usize::from(one % 2 == 1));
        prop_assert!(held.supports(shape([fits[0][a], fits[1][b], fits[2][c]])));
        let wanting = Shape { usage: usages.1, ..shape([0; 3]) };
        prop_assert_eq!(held.supports(wanting), usages.1 & usages.0 == usages.1);
    }
}

proptest! {
    /// 記述 1 の語は、控えを通して変わらない。
    #[test]
    fn a_block_keeps_its_description(words in any::<[u32; 14]>()) {
        prop_assert_eq!(crate::state::Block::read(words).described(), words);
    }
}
