use proptest::prelude::*;

use super::{Amount, Bar, Ends, Level, LevelStyle, Slider};

fn amount(value: f64) -> Amount {
    Amount::new(value).unwrap()
}

fn ends(low: f64, high: f64) -> Ends {
    Ends { low: amount(low), high: amount(high) }
}

fn slider(low: f64, high: f64) -> Slider {
    Slider::default().with_ends(ends(low, high)).unwrap()
}

/// macOS の記録と同じ数 (`guest/mac/golden/appkit-slider.stdout`)。
#[test]
fn a_slider_moves_as_on_macos() {
    let made = Slider::default();
    for (given, kept) in [(0.75_f64, 0.75_f64), (1.0 / 3.0, 1.0 / 3.0), (-2.0, 0.0), (7.0, 1.0), (0.5, 0.5)] {
        assert_eq!(made.set(amount(given)).unwrap().value().get().to_bits(), kept.to_bits());
    }
    let wide = slider(0.0, 200.0).set(amount(100.0)).unwrap();
    let narrow = wide.with_ends(ends(0.0, 50.0)).unwrap();
    assert_eq!(narrow.value().get().to_bits(), 50.0_f64.to_bits());
    assert_eq!(narrow.with_ends(ends(300.0, 200.0)).unwrap().value().get().to_bits(), 300.0_f64.to_bits());
    assert_eq!(made.with_ends(ends(0.0, -5.0)).unwrap().set(amount(7.0)).unwrap().value().get().to_bits(), 0.0_f64.to_bits());
}

/// macOS の記録と同じ目盛り。
#[test]
fn ticks_snap_as_on_macos() {
    let eleven = Slider::default().with_ticks(11).unwrap().set(amount(0.52)).unwrap().with_only_ticks(true).unwrap();
    assert_eq!(eleven.value().get().to_bits(), 0.5_f64.to_bits());
    for (given, kept) in [(0.55_f64, 0.5_f64), (0.550_000_1, 0.600_000_000_000_000_1), (0.99, 1.0), (0.33, 0.300_000_000_000_000_04)] {
        assert_eq!(eleven.set(amount(given)).unwrap().value().get().to_bits(), f64::to_bits(kept), "{given}");
    }
    let three = Slider::default().with_ticks(3).unwrap().with_only_ticks(true).unwrap();
    for (given, kept) in [(0.25_f64, 0.0_f64), (0.75, 0.5), (0.250_000_1, 0.5)] {
        assert_eq!(three.set(amount(given)).unwrap().value().get().to_bits(), f64::to_bits(kept), "{given}");
    }
    // (端を変えるだけでは吸い付かず、目盛りの数を変えると吸い付く)
    let wider = three.set(amount(0.5)).unwrap().with_ends(ends(0.0, 10.0)).unwrap();
    assert_eq!(wider.value().get().to_bits(), 0.5_f64.to_bits());
    let moved = wider.set(amount(7.5)).unwrap().with_ends(ends(0.0, 20.0)).unwrap();
    assert_eq!(moved.value().get().to_bits(), 5.0_f64.to_bits());
    for (ticks, kept) in [(6, 4.0_f64), (2, 0.0), (1, 10.0), (0, 5.0)] {
        assert_eq!(moved.with_ticks(ticks).unwrap().value().get().to_bits(), f64::to_bits(kept), "{ticks}");
    }
}

fn text(units: &[u16]) -> String {
    units.iter().map(|&unit| char::from(u8::try_from(unit).unwrap())).collect()
}

/// macOS の記録と同じ文字と整数。
#[test]
fn a_number_is_written_as_on_macos() {
    for (value, written, whole) in [
        (0.0, "0", 0),
        (0.1, "0.1", 0),
        (1.0 / 3.0, "0.333333", 0),
        (1_234_567.5, "1.23457e+06", 1_234_567),
        (100_000.0, "100000", 100_000),
        (1_000_000.0, "1e+06", 1_000_000),
        (0.000_012_345_678_9, "1.23457e-05", 0),
        (123_456.7, "123457", 123_456),
        (-0.25, "-0.25", 0),
    ] {
        assert_eq!(text(&amount(value).written()), written);
        assert_eq!(amount(value).whole(), Some(whole));
    }
    assert_eq!(amount(1e12).whole(), None);
}

proptest! {
    #[test]
    fn a_slider_stays_between_its_ends(low in -1e6..1e6_f64, width in 0.0..1e6_f64, given in -1e7..1e7_f64) {
        let ends = ends(low, low + width);
        let made = Slider::default().with_ends(ends).unwrap().set(amount(given)).unwrap();
        let value = made.value().get();
        prop_assert!(value >= low && value <= low + width);
        prop_assert!(Amount::new(f64::INFINITY).is_none() && Amount::new(f64::NAN).is_none());
    }

    #[test]
    fn a_ticked_slider_rests_on_a_tick(ticks in 2..50_u32, given in -2.0..2.0_f64) {
        let made = Slider::default().set(amount(given)).unwrap().with_only_ticks(true).unwrap().with_ticks(ticks).unwrap();
        let place = made.value().get() * f64::from(ticks.saturating_sub(1));
        let snapped = (place - place.round()).abs() < 1e-9;
        prop_assert!(snapped);
        prop_assert_eq!(made.set(made.value()).unwrap().value(), made.value());
    }

    #[test]
    fn a_bar_is_clamped_only_when_its_value_is_set(given in -500.0..500.0_f64, by in -500.0..500.0_f64, high in -100.0..400.0_f64) {
        let set = Bar::default().set(amount(given)).unwrap();
        prop_assert!((0.0..=100.0).contains(&set.value().get()));
        let added = set.increment(amount(by)).unwrap();
        let expected = (set.value().get() + by).clamp(0.0, 100.0);
        prop_assert_eq!(added.value().get().to_bits(), expected.to_bits());
        prop_assert_eq!(added.with_ends(ends(0.0, high)).value(), added.value());
    }
}

proptest! {
    /// 形の番号は往復し、ほかの番号の形は無い。初めの値と範囲は、macOS の記録と同じ。
    #[test]
    fn a_level_keeps_the_value_it_is_given(number in any::<u64>()) {
        let found = LevelStyle::from_number(number).map(LevelStyle::number);
        prop_assert_eq!(found, (number < 4).then_some(number));
        let made = Level::default();
        prop_assert_eq!((made.style, made.value, made.ends), (LevelStyle::Discrete, Amount::ZERO, ends(0.0, 5.0)));
    }
}
