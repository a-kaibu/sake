//! 口の状態を、呼び出しの列を文法として読んだ答えと照らす。

use proptest::prelude::*;

use super::{Counts, Fault, Path, Step};

/// 線の数は、端の値も混ぜる。
fn amount() -> impl Strategy<Value = u32> {
    prop_oneof![0..4_u32, Just(u32::MAX), any::<u32>()]
}

fn known() -> impl Strategy<Value = bool> {
    prop::bool::weighted(0.9)
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        known().prop_map(Step::Setting),
        known().prop_map(Step::Begin),
        amount().prop_map(Step::Segments),
        known().prop_map(Step::Arc),
        prop::option::weighted(0.9, any::<bool>()).prop_map(Step::End),
    ]
}

/// 列を頭から読む: 図形の外では設定と図形の始まりだけ、中では設定と線と弧と終わりだけが並べる。初めに外れた所の誤りが答え。
fn read(steps: &[Step]) -> Result<Counts, Fault> {
    let (mut figures, mut segments) = (0_u64, 0_u64);
    let mut rest = steps.iter();
    while let Some(outside) = rest.next() {
        match *outside {
            Step::Setting(true) => continue,
            Step::Begin(true) => figures = figures.strict_add(1),
            Step::Setting(false) | Step::Begin(false) => return Err(Fault::Argument),
            Step::Segments(_) | Step::Arc(_) | Step::End(_) => return Err(Fault::State),
        }
        loop {
            match rest.next().copied() {
                Some(Step::Setting(true)) => {}
                Some(Step::Segments(count)) => segments = segments.strict_add(u64::from(count)),
                Some(Step::Arc(true)) => segments = segments.strict_add(1),
                Some(Step::End(Some(closed))) => {
                    segments = segments.strict_add(u64::from(closed));
                    break;
                }
                Some(Step::Setting(false) | Step::Arc(false) | Step::End(None)) => return Err(Fault::Argument),
                Some(Step::Begin(_)) | None => return Err(Fault::State),
            }
        }
    }
    let held = |count: u64| u32::try_from(count).unwrap_or(u32::MAX);
    Ok(Counts { figures: held(figures), segments: held(segments) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn close_answers_what_reading_the_calls_answers(steps in prop::collection::vec(step(), 0..24)) {
        let mut path = Path::default();
        prop_assert_eq!(path.open(), Ok(()));
        let mut taken = true;
        for step in &steps {
            let now = path.take(*step);
            // 一度断った口は、後の呼び出しを受けない。
            prop_assert!(taken || !now);
            taken = now;
        }
        let expected = read(&steps);
        prop_assert_eq!(path.close(), expected.map(|_| ()));
        prop_assert_eq!(path.counts(), expected.map_err(|_| Fault::State));
        // 閉じた道は何も受けず、開き直せない。
        let closed = path;
        prop_assert!(!path.take(Step::Setting(true)));
        prop_assert_eq!(path.open(), Err(Fault::State));
        prop_assert_eq!(path.close(), Err(Fault::State));
        prop_assert_eq!(path, closed);
    }
}
