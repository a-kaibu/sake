use std::convert::Infallible;

use proptest::prelude::*;

use super::{Cylinder, Disk, DrawStyle, Fault, Normals, Orientation, Plate, Quadric, Shape, Sink, Sphere, Stroke, draw};

impl Sink for Vec<Stroke> {
    type Stop = Infallible;

    fn put(&mut self, stroke: Stroke) -> Result<(), Infallible> {
        self.push(stroke);
        Ok(())
    }
}

fn drawn(quadric: Quadric, shape: Shape) -> (Result<(), Fault>, Vec<Stroke>) {
    let mut strokes = Vec::new();
    let done = draw(quadric, shape, &mut strokes).unwrap();
    (done, strokes)
}

#[test]
fn unknown_numbers_are_refused() {
    for number in [0, 1, 99_999, 100_003, 100_009, 100_014, 100_019, 100_022, u32::MAX] {
        assert_eq!(DrawStyle::from_number(number), None);
        assert_eq!(Normals::from_number(number), None);
        assert_eq!(Orientation::from_number(number), None);
    }
}

#[test]
fn the_numbers_round_trip() {
    for style in [DrawStyle::Point, DrawStyle::Line, DrawStyle::Fill, DrawStyle::Silhouette] {
        assert_eq!(DrawStyle::from_number(style.number()), Some(style));
    }
    for normals in [Normals::Smooth, Normals::Flat, Normals::None] {
        assert_eq!(Normals::from_number(normals.number()), Some(normals));
    }
    for orientation in [Orientation::Outside, Orientation::Inside] {
        assert_eq!(Orientation::from_number(orientation.number()), Some(orientation));
    }
}

#[test]
fn sweeps_are_folded() {
    let folded = |start, sweep| {
        let Plate { disk } = Plate::new(Disk { inner: 0.0, outer: 1.0, slices: 1000, loops: 1, start, sweep });
        (disk.start, disk.sweep, disk.slices)
    };
    assert_eq!(folded(10.0, 500.0), (10.0, 360.0, 239));
    assert_eq!(folded(10.0, -500.0), (10.0, 360.0, 239));
    assert_eq!(folded(-45.0, -90.0), (-135.0, 90.0, 239));
}

#[test]
fn flat_outlines_of_solids_are_refused() {
    let quadric = Quadric { normals: Normals::Flat, style: DrawStyle::Line, ..Quadric::NEW };
    let sphere = Shape::Sphere(Sphere { radius: 1.0, slices: 4, stacks: 3 });
    let cylinder = Shape::Cylinder(Cylinder { base: 1.0, top: 1.0, height: 1.0, slices: 4, stacks: 3 });
    for shape in [sphere, cylinder] {
        assert_eq!(drawn(quadric, shape), (Err(Fault::UnsetNormals), Vec::new()));
    }
}

fn quadrics() -> impl Strategy<Value = Quadric> {
    (
        prop_oneof![Just(Normals::Smooth), Just(Normals::Flat), Just(Normals::None)],
        any::<bool>(),
        prop_oneof![Just(Orientation::Outside), Just(Orientation::Inside)],
        prop_oneof![Just(DrawStyle::Point), Just(DrawStyle::Line), Just(DrawStyle::Fill), Just(DrawStyle::Silhouette)],
    )
        .prop_map(|(normals, textured, orientation, style)| Quadric { normals, textured, orientation, style })
}

fn sizes() -> impl Strategy<Value = f64> {
    prop_oneof![-1.0..4.0f64, Just(0.0), Just(f64::NAN), Just(f64::INFINITY), any::<f64>()]
}

fn shapes() -> impl Strategy<Value = Shape> {
    let parts = || prop_oneof![-2..12i32, Just(i32::MIN)];
    prop_oneof![
        (sizes(), parts(), parts()).prop_map(|(radius, slices, stacks)| Shape::Sphere(Sphere { radius, slices, stacks })),
        (sizes(), sizes(), sizes(), parts(), parts()).prop_map(|(base, top, height, slices, stacks)| Shape::Cylinder(Cylinder { base, top, height, slices, stacks })),
        (sizes(), sizes(), parts(), parts(), sizes(), sizes()).prop_map(|(inner, outer, slices, loops, start, sweep)| Shape::Disk(Disk { inner, outer, slices, loops, start, sweep })),
    ]
}

proptest! {
    #[test]
    fn strokes_are_bracketed(quadric in quadrics(), shape in shapes()) {
        let (done, strokes) = drawn(quadric, shape);
        prop_assert_eq!(done.is_err(), strokes.is_empty());
        let mut open = false;
        for stroke in strokes {
            match stroke {
                Stroke::Begin(_) => {
                    prop_assert!(!open);
                    open = true;
                }
                Stroke::End => {
                    prop_assert!(open);
                    open = false;
                }
                Stroke::Vertex(_) => prop_assert!(open),
                Stroke::TexCoord(_) => prop_assert!(open && quadric.textured),
                Stroke::Normal(_) => prop_assert!(quadric.normals != Normals::None),
            }
        }
        prop_assert!(!open);
    }
}
