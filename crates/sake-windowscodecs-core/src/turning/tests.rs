use proptest::prelude::*;
use sake_image::Turn;

use super::*;

fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Bitmap), Just(Kind::Clipper), Just(Kind::Filter)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 初期化した変換だけが向きを持ち、参照は源を指す。横と縦を入れ替えるビットマップは二つ、絵を作る源は一つか二つ。
    #[test]
    fn only_a_ready_turner_turns(source in 1_u32.., kind in kinds(), options in 0_u32..32) {
        let turner = Turner { source, kind, turn: Turn::of_options(options) };
        let swaps = turner.turn.swaps();
        let held = match kind {
            Kind::Bitmap => if swaps { 2 } else { 1 },
            Kind::Clipper => 1,
            Kind::Filter => 2,
        };
        prop_assert_eq!(turner.holds(), vec![source; held]);
        prop_assert_eq!(Turning::Ready(turner).holds(), turner.holds());
        let ready = Turning::Ready(turner);
        prop_assert_eq!(ready.ready(), Ok(&turner));
        prop_assert_eq!(Turning::Refused(source).holds(), vec![source]);
        prop_assert!(Turning::New.holds().is_empty());
        let new = Turning::New;
        prop_assert_eq!(new.ready(), Err(Refusal::NotInitialized));
        let refused = Turning::Refused(source);
        prop_assert_eq!(refused.ready(), Err(Refusal::NotInitialized));
    }
}
