use proptest::prelude::*;

use super::{DEVICES, DeviceFace, Edition, Entry, FACES, Named, Rasterizer, Refusal, rasterizer_of};

/// guest/d3d6make.golden と guest/d3d7hal.golden の、入口ごとの GUID の答え。
#[test]
fn each_entry_makes_what_windows_makes() {
    let answers = |entry| DEVICES.map(|(_, named)| rasterizer_of(named, entry));
    let (ok, no, bad) = (|r| Ok::<Rasterizer, Refusal>(r), Err(Refusal::NoInterface), Err(Refusal::Invalid));
    assert_eq!(answers(Entry::Early), [ok(Rasterizer::Ramp), ok(Rasterizer::Rgb), ok(Rasterizer::Mmx), ok(Rasterizer::Hal), bad, no, no]);
    assert_eq!(answers(Entry::Third), [bad, ok(Rasterizer::Rgb), ok(Rasterizer::Mmx), ok(Rasterizer::Hal), bad, no, no]);
    assert_eq!(answers(Entry::Seventh), [bad, ok(Rasterizer::Rgb), ok(Rasterizer::Mmx), ok(Rasterizer::Hal), ok(Rasterizer::Tnl), no, no]);
}

#[test]
fn a_device_answers_faces_up_to_its_own() {
    let shown = |edition: Edition| FACES.map(|(_, iid)| DeviceFace::of_iid(&iid, edition.face()).is_some());
    assert_eq!(shown(Edition::First { counts: 1 }), [true, true, false, false]);
    assert_eq!(shown(Edition::Second), [true, true, true, false]);
    assert_eq!(shown(Edition::Third), [true, true, true, true]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// GUID の 1 バイトでも違えば知らないものになる。
    #[test]
    fn one_changed_byte_is_unknown(which in 0usize..DEVICES.len(), at in 0usize..16, change in 1u8..=255) {
        let mut wanted = DEVICES.get(which).map_or([0; 16], |(known, _)| *known);
        if let Some(byte) = wanted.get_mut(at) {
            *byte ^= change;
        }
        prop_assert_eq!(Named::of(&wanted), Named::Unknown);
        prop_assert!(Named::of(wanted.get(..at).unwrap_or_default()) == Named::Unknown);
    }

    #[test]
    fn anything_else_has_no_face(iid: [u8; 16]) {
        prop_assume!(FACES.iter().all(|(_, known)| *known != iid));
        prop_assert_eq!(DeviceFace::of_iid(&iid, DeviceFace::Third), None);
    }

    /// 作れる装置は、頼んだ GUID の装置そのもの。どの入口でも作れるものと、一つの入口だけのものがある。
    #[test]
    fn a_made_device_is_the_named_one(which in 0usize..DEVICES.len(), entry in prop::sample::select(vec![Entry::Early, Entry::Third, Entry::Seventh])) {
        let Some((wanted, _)) = DEVICES.get(which) else { return Ok(()) };
        let named = Named::of(wanted);
        match rasterizer_of(named, entry) {
            Ok(rasterizer) => {
                prop_assert_eq!(named, Named::Drawing(rasterizer));
                prop_assert_eq!(rasterizer.holds(), if matches!(rasterizer, Rasterizer::Hal | Rasterizer::Tnl) { 7 } else { 6 });
                prop_assert!(!rasterizer.draws_in_software() || rasterizer_of(named, Entry::Early) == rasterizer_of(named, Entry::Seventh));
            }
            Err(refusal) => prop_assert_eq!(refusal == Refusal::NoInterface, matches!(named, Named::Reference | Named::Null)),
        }
    }

    /// 装置の顔は、自分の版までの顔だけを答える。
    #[test]
    fn faces_open_up_to_the_edition(edition in prop_oneof![any::<u32>().prop_map(|counts| Edition::First { counts }), Just(Edition::Second), Just(Edition::Third)], at in 0usize..FACES.len()) {
        let Some((face, iid)) = FACES.get(at) else { return Ok(()) };
        let newest = match edition {
            Edition::First { .. } => 1,
            Edition::Second => 2,
            Edition::Third => 3,
        };
        prop_assert_eq!(DeviceFace::of_iid(iid, edition.face()), (at <= newest).then_some(*face));
    }
}
