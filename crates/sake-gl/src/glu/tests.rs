use proptest::prelude::*;

use super::*;

fn turn(lens: Lens) -> Turn {
    let (sine, cosine) = libm::sincos(lens.radians());
    Turn { sine, cosine }
}

fn identity() -> Columns {
    core::array::from_fn(|at| if at % 5 == 0 { 1.0 } else { 0.0 })
}
const PORT: Port = Port { x: 10, y: 20, width: 640, height: 480 };

#[test]
fn a_flat_lens_has_no_matrix() {
    let lens = Lens { fovy: 60.0, aspect: 1.0, near: 1.0, far: 10.0 };
    assert!(lens.matrix(turn(lens)).is_some());
    for flat in [Lens { aspect: 0.0, ..lens }, Lens { far: 1.0, ..lens }, Lens { fovy: 0.0, ..lens }] {
        assert_eq!(flat.matrix(turn(flat)), None);
    }
}

#[test]
fn an_empty_region_picks_nothing() {
    let region = Region { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
    assert!(region.has_area());
    assert!(!Region { width: 0.0, ..region }.has_area());
    assert!(!Region { height: -1.0, ..region }.has_area());
}

#[test]
fn a_singular_matrix_has_no_inverse() {
    let view = View { model: [0.0; 16], projection: identity(), port: PORT };
    assert_eq!(view.unproject([0.0; 3]), None);
}

#[test]
fn a_point_on_the_eye_is_not_projected() {
    let view = View { model: identity(), projection: [0.0; 16], port: PORT };
    assert_eq!(view.project([1.0, 2.0, 3.0]), None);
}

#[test]
fn a_missing_number_has_one_shape() {
    assert_eq!(settled(f64::NAN).to_bits(), 0xfff8_0000_0000_0000);
    assert_eq!(settled(1.5), 1.5);
}

#[test]
fn every_listed_string_has_bytes() {
    assert!(GluString::all().all(|name| name.bytes().is_some_and(|bytes| bytes.ends_with(&[0]))));
    assert_eq!(GluString::Name(1).bytes(), None);
}

proptest! {
    #[test]
    fn projected_points_come_back(point in prop::array::uniform3(-10.0f64..10.0), spin in 0.1f64..1.4, shift in -5.0f64..5.0) {
        let (s, c) = (libm::sin(spin), libm::cos(spin));
        let model = [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, shift, 0.0, -20.0, 1.0];
        let lens = Lens { fovy: 60.0, aspect: 1.0, near: 1.0, far: 100.0 };
        let projection = lens.matrix(turn(lens)).unwrap();
        let view = View { model, projection, port: PORT };
        let back = view.unproject(view.project(point).unwrap()).unwrap();
        for (a, b) in back.iter().zip(point) {
            prop_assert!((a - b).abs() < 1e-6);
        }
    }
}

proptest::proptest! {
    #[test]
    fn a_region_has_area_when_neither_side_is_nonpositive(width in proptest::prelude::any::<f64>(), height in proptest::prelude::any::<f64>()) {
        let nothing = |side: f64| side <= 0.0;
        let region = Region { x: 0.0, y: 0.0, width, height };
        proptest::prop_assert_eq!(region.has_area(), !nothing(width) && !nothing(height));
    }
}
