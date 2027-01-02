use super::*;

#[test]
fn every_kind_is_chosen_for_its_own_guid() {
    for (kind, bits) in [(Kind::Gray8, 8), (Kind::Bgr24, 24), (Kind::Cmyk32, 32)] {
        assert_eq!(negotiated(kind.guid()), kind);
        assert_eq!(kind.bytes() * 8, bits);
    }
}

#[test]
fn gray_and_color_sources_do_not_cross() {
    use sake_image::Format;

    for from in [Format::BlackWhite, Format::Gray2, Format::Gray4, Format::Gray8, Format::Gray16] {
        assert!(Kind::Gray8.converts(from) && !Kind::Bgr24.converts(from) && !Kind::Cmyk32.converts(from));
    }
    for from in [Format::Bgr555, Format::Bgr24, Format::Bgra32, Format::Rgb48, Format::Rgba64] {
        assert!(Kind::Bgr24.converts(from) && !Kind::Gray8.converts(from) && !Kind::Cmyk32.converts(from));
    }
}
