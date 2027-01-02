use super::{Contents, Expect, Fixed};
use crate::cases::User32Case;
use proptest::prelude::*;

fn fixed() -> impl Strategy<Value = (Fixed, User32Case)> {
    prop_oneof![
        Just((Fixed::Pos, User32Case::WindowPosRewritten)),
        Just((Fixed::Style, User32Case::StyleStructRewritten)),
        Just((Fixed::Measure, User32Case::UahMeasureChanged)),
        Just((Fixed::Text, User32Case::NonDefaultAnswer)),
    ]
}

proptest! {
    #[test]
    fn equals_accepts_only_its_value(wanted: u32, result: u32) {
        let answer = Expect::Equals(wanted).accept(result);
        prop_assert_eq!(answer.is_ok(), result == wanted);
        prop_assert_eq!(Expect::Equals(wanted).accept(wanted), Ok(()));
    }

    #[test]
    fn only_zero_refuses(result: u32) {
        let refused = result == 0;
        prop_assert_eq!(Expect::Activation.accept(result), if refused { Err(User32Case::NcActivateRefused) } else { Ok(()) });
        prop_assert_eq!(Expect::Opening.accept(result), if refused { Err(User32Case::QueryOpenRefused) } else { Ok(()) });
    }

    #[test]
    fn any_rewritten_byte_is_refused((kind, case) in fixed(), sent in prop::collection::vec(any::<u8>(), 1..64), at: prop::sample::Index, flip in 1_u8..) {
        prop_assert_eq!(kind.unchanged(Contents { sent: &sent, got: Some(&sent) }), Ok(()));
        prop_assert_eq!(kind.unchanged(Contents { sent: &sent, got: None }), Err(case));
        let mut got = sent.clone();
        let at = at.index(got.len());
        if let Some(byte) = got.get_mut(at) {
            *byte ^= flip;
        }
        prop_assert_eq!(kind.unchanged(Contents { sent: &sent, got: Some(&got) }), Err(case));
    }
}
