//! 版と番地の記録の性質。比べる相手は、版から番地への素朴な表と、版の順番。

use proptest::prelude::*;
use proptest::sample::select;

use super::*;

const DRAWS: [DrawVersion; 4] = [DrawVersion::First, DrawVersion::Second, DrawVersion::Fourth, DrawVersion::Seventh];
const SURFACES: [SurfaceVersion; 5] = [SurfaceVersion::First, SurfaceVersion::Second, SurfaceVersion::Third, SurfaceVersion::Fourth, SurfaceVersion::Seventh];

/// 版が IDirectDraw(Surface)4 以後か。
fn later(surface: SurfaceVersion) -> bool {
    surface >= SurfaceVersion::Fourth
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn known_versions_behave_as_a_map(made in select(SURFACES.to_vec()), adds in proptest::collection::vec((select(SURFACES.to_vec()), any::<u32>()), 0..8), core: u32, asked in select(SURFACES.to_vec())) {
        let mut faces = Faces::new(made);
        let mut model: Vec<(SurfaceVersion, u32)> = Vec::new();
        for (version, at) in adds {
            if version == made || model.iter().any(|(known, _)| *known == version) {
                continue;
            }
            let room = model.len() < 4;
            prop_assert_eq!(faces.add(version, at), room);
            if room {
                model.push((version, at));
            }
        }
        let held = model.iter().find(|(version, _)| *version == asked).map(|(_, at)| *at);
        prop_assert_eq!(faces.find(core, asked), if asked == made { Some(core) } else { held });
        prop_assert_eq!(faces.others().into_iter().flatten().collect::<Vec<_>>(), model.iter().map(|(_, at)| *at).collect::<Vec<_>>());
        prop_assert_eq!(faces.made(), made);
    }

    #[test]
    fn surface_versions_agree_on_the_description(surface in select(SURFACES.to_vec())) {
        prop_assert_eq!(surface.form(), if later(surface) { DescForm::Second } else { DescForm::First });
        prop_assert_eq!(surface.caps_words(), if later(surface) { 4 } else { 1 });
        prop_assert_eq!(surface.attached(), if later(surface) { surface } else { SurfaceVersion::First });
    }

    #[test]
    fn draw_versions_make_surfaces_of_their_generation(draw in select(DRAWS.to_vec())) {
        let fourth_or_later = draw >= DrawVersion::Fourth;
        prop_assert_eq!(draw.held(), fourth_or_later);
        prop_assert_eq!(later(draw.surface()), fourth_or_later);
        prop_assert_eq!(draw.of_dc_surface() == SurfaceVersion::Seventh, draw == DrawVersion::Seventh);
        prop_assert!(draw.of_dc_surface() == SurfaceVersion::Seventh || draw.of_dc_surface() == SurfaceVersion::First);
    }

    #[test]
    fn a_description_size_names_one_form(size in prop_oneof![Just(0x6cu32), Just(0x7cu32), any::<u32>()]) {
        let form = form_of(size);
        prop_assert_eq!(form.map(DescForm::size), (size == 0x6c || size == 0x7c).then_some(size));
        if let Some(form) = form {
            prop_assert_eq!(form.frame().saturating_add(form.size()).saturating_add(12), if form == DescForm::First { 0x280 } else { 0x1c0 });
        }
    }

    /// どの表の IID も自分の版を指し、作り方の違う DirectDraw には無い。
    #[test]
    fn interface_ids_name_their_version(iid: [u8; 16], maker in select(vec![Maker::Old, Maker::Ex]), row in 0usize..6) {
        let listed = |known: &[u8; 16]| *known == iid;
        prop_assert_eq!(SurfaceVersion::of_iid(&iid).is_some(), SURFACE_IDS.iter().any(|(_, known)| listed(known)));
        let (version, known) = SURFACE_IDS[row];
        prop_assert_eq!(SurfaceVersion::of_iid(&known), Some(version));
        let (version, known) = draw::DRAWS[row.rem_euclid(draw::DRAWS.len())];
        prop_assert_eq!(DrawVersion::of_iid(&known), Some(version));
        let ((by, version), known) = direct::DIRECT3DS[row.rem_euclid(direct::DIRECT3DS.len())];
        prop_assert_eq!(Direct3dVersion::of_iid(&known, maker), (by == maker).then_some(version));
        let ((by, version), known) = direct::TEXTURES[row.rem_euclid(direct::TEXTURES.len())];
        prop_assert_eq!(TextureVersion::of_iid(&known, maker), (by == maker).then_some(version));
        prop_assert_eq!(maker.no_surface_interface(), if maker == Maker::Old { 0x8007_0057 } else { 0x8000_4002 });
    }
}
