//! フォントと色の値。

use proptest::prelude::*;

use super::{Channel, Face, Points, Srgb, Trait};

fn face() -> impl Strategy<Value = Face> {
    prop::sample::select(Face::all().collect::<Vec<_>>())
}

proptest! {
    #[test]
    fn a_name_and_its_face_agree(face in face()) {
        let name: Vec<u16> = face.name().encode_utf16().collect();
        let found = Face::named(&name);
        prop_assert_eq!(found, (!face.name().starts_with(".SFNS")).then_some(face));
        let family: Vec<u16> = face.family_name().encode_utf16().collect();
        if let Some(named) = Face::named(&family) {
            prop_assert_eq!(named.family, face.family);
            prop_assert!(!named.bold && !named.italic);
        }
    }

    #[test]
    fn a_trait_is_added_once(face in face(), added in prop::sample::select(vec![Trait::Italic, Trait::Bold])) {
        let with = face.with(added);
        prop_assert_eq!(with.with(added), with);
        prop_assert_eq!(with.family_name(), face.family_name());
        prop_assert_eq!(with.family, face.family);
        let mask = match added {
            Trait::Italic => 1,
            Trait::Bold => 2,
        };
        prop_assert_eq!(Trait::of(mask), Some(added));
        prop_assert_eq!(with.traits(), face.traits() | mask);
    }

    #[test]
    fn sizes_and_channels_are_kept(size in any::<f64>(), channels in [0.0_f64..=1.0, 0.0_f64..=1.0, 0.0_f64..=1.0, 0.0_f64..=1.0]) {
        let kept = Points::new(size).map(Points::bits);
        prop_assert_eq!(kept, (size.is_finite() && size > 0.0).then(|| size.to_bits()));
        let color = Srgb::new(channels).unwrap();
        let [red, green, blue, alpha] = channels.map(f64::to_bits);
        prop_assert_eq!([Channel::Red, Channel::Green, Channel::Blue, Channel::Alpha].map(|channel| color.bits(channel)), [red, green, blue, alpha]);
        prop_assert_eq!(Srgb::new([1.5, 0.0, 0.0, 0.0]), None);
    }
}
