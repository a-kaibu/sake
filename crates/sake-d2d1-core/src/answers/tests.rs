use proptest::prelude::*;

use super::*;

#[test]
fn refusals_have_their_codes() {
    assert_eq!(hresult(crate::Refused::Argument), Ok(0x8007_0057));
    assert_eq!(hresult(crate::Refused::PixelFormat), Ok(0x8898_2F80));
    assert_eq!(hresult(crate::Refused::Memory), Ok(0x8007_000E));
}

proptest! {
    #[test]
    fn only_the_top_bit_fails(result in any::<u32>()) {
        prop_assert_eq!(succeeded(result).is_ok(), result < 0x8000_0000);
    }
}
