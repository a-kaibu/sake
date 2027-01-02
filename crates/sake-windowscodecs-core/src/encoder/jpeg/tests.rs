use super::*;

#[test]
fn every_kind_is_chosen_for_its_own_guid() {
    for (kind, bits) in [(Kind::Gray8, 8), (Kind::Bgr24, 24), (Kind::Cmyk32, 32)] {
        assert_eq!(negotiated(kind.guid()), kind);
        assert_eq!(kind.bytes() * 8, bits);
    }
}
