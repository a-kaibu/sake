//! 作れない説明の答えの性質の試験。

use proptest::prelude::*;

use super::*;

fn refused() -> impl Strategy<Value = Refused> {
    let unmeasured = [
        Unmeasured::BufferFlags,
        Unmeasured::TextureFlags,
        Unmeasured::VideoFormat,
        Unmeasured::HugeTexture,
        Unmeasured::SharedExponent,
        Unmeasured::LayoutElements,
    ];
    prop::sample::select([Refused::Bad, Refused::TooBig].into_iter().chain(unmeasured.map(Refused::Unmeasured)).collect::<Vec<_>>())
}

proptest! {
    #[test]
    fn only_measured_refusals_have_a_code(refused in refused()) {
        let answer = refusal(refused);
        match refused {
            Refused::Bad => prop_assert_eq!(answer, Ok(E_INVALIDARG)),
            Refused::TooBig => prop_assert_eq!(answer, Ok(E_OUTOFMEMORY)),
            Refused::Unmeasured(_) => {
                let stops = matches!(answer, Err(Halt::Refused(_)));
                prop_assert!(stops);
            }
        }
    }
}
