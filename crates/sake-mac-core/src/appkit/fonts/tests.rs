//! フォントと色の値。

use proptest::prelude::*;

use super::{Channel, Face, Family, Points, Srgb, Trait};

fn face() -> impl Strategy<Value = Face> {
    prop::sample::select(Face::ALL.to_vec())
}

proptest! {
    #[test]
    fn a_name_and_its_face_agree(face in face()) {
        let name: Vec<u16> = face.name().encode_utf16().collect();
        let found = Face::named(&name);
        prop_assert_eq!(found, (!face.name().starts_with(".SFNS")).then_some(face));
        let family: Vec<u16> = face.family_name().encode_utf16().collect();
        if let Some(named) = Face::named(&family) {
            prop_assert_eq!(named.family_name(), face.family_name());
            prop_assert!(!named.bold && !named.italic);
        }
    }

    #[test]
    fn a_trait_is_added_once(face in face(), added in prop::sample::select(vec![Trait::Italic, Trait::Bold])) {
        let Some(with) = face.with(added) else {
            prop_assert_eq!(face.family, Family::HelveticaLight);
            return Ok(());
        };
        prop_assert_eq!(with.with(added), Some(with));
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
    fn sizes_and_channels_are_kept(size in any::<f64>(), channels in [-2.0_f64..=2.0, -2.0_f64..=2.0, -2.0_f64..=2.0, -2.0_f64..=2.0]) {
        let kept = Points::new(size).map(Points::bits);
        prop_assert_eq!(kept, (size.is_finite() && size > 0.0).then(|| size.to_bits()));
        let color = Srgb::new(channels).unwrap();
        let [red, green, blue, alpha] = channels.map(f64::to_bits);
        prop_assert_eq!([Channel::Red, Channel::Green, Channel::Blue, Channel::Alpha].map(|channel| color.bits(channel)), [red, green, blue, alpha]);
        prop_assert_eq!(Srgb::new([f64::NAN, 0.0, 0.0, 0.0]), None);
    }

    #[test]
    fn a_byte_channel_reads_back(byte in any::<u8>()) {
        let color = Srgb::new([f64::from(byte) / 255.0, 0.25, 0.75, 1.5]).unwrap();
        prop_assert_eq!([Channel::Red, Channel::Green, Channel::Blue, Channel::Alpha].map(|channel| color.byte(channel)), [Some(byte), Some(64), Some(191), None]);
    }
}
