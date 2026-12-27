use proptest::prelude::*;

use super::{Put, Stage, Texels, texstate_default};

/// 段の状態を置くか、レンダーステートが変わるか。
#[derive(Clone, Copy, Debug)]
enum Change {
    Stage(u32, u32),
    Render(usize, u32),
}

fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        (0_u32..24, 0_u32..10).prop_map(|(index, value)| Change::Stage(index, value)),
        (prop_oneof![Just(3_usize), Just(17), Just(18), Just(21), Just(43), Just(44), Just(45), 0_usize..60], 0_u32..10).prop_map(|(index, value)| Change::Render(index, value)),
    ]
}

fn apply(texels: &mut Texels, change: Change) {
    match change {
        Change::Stage(index, value) => texels.put(Put { index, value }),
        Change::Render(index, value) => texels.follow(index, value),
    }
}

/// レンダーステート `index` が `value` のときに段の状態へ置く (番号, 値)。
fn moved(index: usize, value: u32) -> Vec<(u32, u32)> {
    let small = [(1, 1, 1), (2, 2, 1), (3, 1, 2), (4, 2, 2), (5, 1, 3), (6, 2, 3)];
    match index {
        3 => vec![(13, value), (14, value)],
        44 => vec![(13, value)],
        45 => vec![(14, value)],
        43 => vec![(15, value)],
        17 => vec![(16, if value == 2 { 2 } else { 1 })],
        18 => small.iter().find(|row| row.0 == value).map_or_else(Vec::new, |row| vec![(17, row.1), (18, row.2)]),
        21 => {
            let (color, alpha) = [(2, (4, 2)), (3, (13, 3)), (4, (4, 4)), (6, (4, 2)), (8, (7, 3))].iter().find(|row| row.0 == value).map_or((2, 2), |row| row.1);
            vec![(1, color), (4, alpha)]
        }
        _ => Vec::new(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな順に置いても、状態の値は最後にその状態を置いた値で、置いていなければ既定。
    #[test]
    fn the_last_change_wins(changes in prop::collection::vec(change(), 0..40), asked in 0_u32..24) {
        let mut texels = Texels::default();
        let mut expected = None;
        let mut loose = false;
        for change in changes {
            apply(&mut texels, change);
            let puts = match change {
                Change::Stage(index, value) => vec![(index, value)],
                Change::Render(index, value) => moved(index, value),
            };
            for (index, value) in puts {
                if index == asked {
                    expected = Some(value);
                }
                if index == 4 {
                    loose = false;
                }
            }
            if let Change::Render(21, value) = change {
                loose = value == 2 || value == 6;
            }
        }
        prop_assert_eq!(texels.at(asked), expected.unwrap_or_else(|| texstate_default(Stage { stage: 0, state: asked })));
        prop_assert_eq!(texels.loose(), loose);
    }

    /// 同じ変化を二度続けても、一度と同じ。
    #[test]
    fn a_change_repeated_changes_nothing(changes in prop::collection::vec(change(), 0..10), last in change()) {
        let mut once = Texels::default();
        for change in changes {
            apply(&mut once, change);
        }
        apply(&mut once, last);
        let mut twice = once.clone();
        apply(&mut twice, last);
        prop_assert_eq!(
            (0..24).map(|index| once.at(index)).collect::<Vec<_>>(),
            (0..24).map(|index| twice.at(index)).collect::<Vec<_>>()
        );
        prop_assert_eq!(once.loose(), twice.loose());
    }
}
