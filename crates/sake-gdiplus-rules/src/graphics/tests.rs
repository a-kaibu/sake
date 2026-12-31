//! 設定の受け付ける番号と、保存と入れ物の往復の性質。値の根拠は guest/gdipgfx.golden と guest/gdipstate.golden。

use proptest::prelude::*;

use super::*;

fn target() -> impl Strategy<Value = Target> {
    (0_u32..3, any::<u32>()).prop_map(|(kind, id)| match kind {
        0 => Target::Image(id),
        1 => Target::Dc(id),
        _ => Target::Window(id),
    })
}

fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0_u32..16, any::<u32>()]
}

/// 設定が一つでも違う描く先。
fn changed(target: Target, value: u32, origin: [u32; 2]) -> Graphics {
    let mut held = Graphics::on(target);
    (held.mode, held.quality, held.origin) = (value, value, origin);
    held.interpolation = 4;
    held
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_setting_is_kept_or_refused(target in target(), value in number(), scale in prop_oneof![Just(1.0_f32), Just(0.0), Just(-1.0), Just(1.0e10), any::<f32>()]) {
        type Set = fn(&mut Graphics, u32) -> Result<(), Status>;
        type Get = fn(&Graphics) -> u32;
        let settings: [(Set, Get, fn(u32) -> Option<u32>); 5] = [
            (Graphics::set_interpolation, |held| held.interpolation, |value| match value { 0 | 1 => Some(3), 2 => Some(7), 3..=7 => Some(value), _ => None }),
            (Graphics::set_smoothing, |held| held.smoothing, |value| match value { 0 | 1 => Some(3), 2 => Some(4), 3..=5 => Some(value), _ => None }),
            (Graphics::set_hint, |held| held.hint, |value| (value <= 5).then_some(value)),
            (Graphics::set_contrast, |held| held.contrast, |value| (value <= 12).then_some(value)),
            (Graphics::set_unit, |held| held.page.unit.number(), |value| (1..=6).contains(&value).then_some(value)),
        ];
        for (set, get, kept) in settings {
            let mut held = Graphics::on(target);
            let before = held.clone();
            let expected = kept(value);
            prop_assert_eq!(set(&mut held, value), expected.map(|_| ()).ok_or(Status::InvalidParameter));
            if let Some(found) = expected {
                prop_assert_eq!(get(&held), found);
            } else {
                prop_assert_eq!(&held, &before);
            }
        }
        let mut held = Graphics::on(target);
        let scale = Real::from_bits(scale.to_bits());
        let found = held.set_scale(scale);
        prop_assert_eq!(found.is_ok(), Page::accepts(scale));
        prop_assert_eq!(held.page.scale.bits(), if found.is_ok() { scale.bits() } else { Real::ONE.bits() });
    }

    #[test]
    fn saving_and_closing_bring_the_settings_back(target in target(), value in 1_u32.., origin: [u32; 2], id: u32) {
        let mut held = changed(target, value, origin);
        let before = held.settings();
        Graphics::save(&mut held, id);
        held.mode = 0;
        held.origin = [0, 0];
        held.close(id, Kind::Contained);
        prop_assert_eq!(held.mode, 0);
        held.close(id, Kind::Saved);
        prop_assert_eq!(held.settings(), before.clone());

        held.open(id);
        let fresh = Graphics::on(target);
        prop_assert_eq!((held.mode, held.quality, held.interpolation, held.origin), (fresh.mode, fresh.quality, fresh.interpolation, origin));
        prop_assert_eq!(held.world, Matrix::IDENTITY);
        prop_assert_eq!(held.settings().seen(), before.seen());
        prop_assert_eq!(held.placing(), before.placing());
        held.close(id, Kind::Contained);
        prop_assert_eq!(held.settings(), before);
    }

    #[test]
    fn the_transform_of_an_opened_container_is_the_outer_one(target in target(), x in -100_i32..100, y in -100_i32..100, id: u32) {
        let outer = Matrix::of([1, 0, 0, 1, x, y].map(Real::from_int));
        let mut held = Graphics::on(target);
        held.open_under(id, outer);
        prop_assert_eq!(held.base, outer);
        prop_assert_eq!(held.placing(), Matrix::IDENTITY.under(&outer, held.page.dots()));
    }
}

proptest! {
    #[test]
    fn only_a_physical_unit_needs_the_screen(unit in 0_u32..9, skewed in any::<bool>()) {
        let mut graphics = Graphics::on(Target::Image(1));
        graphics.skewed = skewed;
        prop_assert_eq!(graphics.converts(unit), !skewed || !(3..=6).contains(&unit));
    }
}
