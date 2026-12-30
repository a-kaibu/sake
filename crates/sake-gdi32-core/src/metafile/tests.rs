use proptest::prelude::*;
use sake_geom::{Point, Rect};

use super::{MEASURED as SCREEN, Drawing, Format, Heading, Record, Recording, accepts, description_length, frame_of, header_copy, header_size};

fn point() -> impl Strategy<Value = Point<i32>> {
    (-200_000..200_000i32, -200_000..200_000i32).prop_map(|(x, y)| Point { x, y })
}

fn record() -> impl Strategy<Value = Record> {
    prop_oneof![point().prop_map(Record::MoveTo), point().prop_map(Record::LineTo)]
}

fn drawn(records: &[Record]) -> Drawing {
    let mut drawing = Drawing::default();
    for record in records {
        match *record {
            Record::MoveTo(to) => {
                drawing.move_to(to);
            }
            Record::LineTo(to) => drawing.line_to(to),
        }
    }
    drawing
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..].first_chunk::<4>().copied().unwrap())
}

/// バイト列を golden と同じ大文字の 16 進にする。
fn spelled(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        std::fmt::Write::write_fmt(&mut text, format_args!("{byte:02X}")).unwrap();
    }
    text
}

#[test]
fn the_frame_is_given_or_taken_from_the_bounds() {
    // guest/gdimeta.golden の bound.2 と bound.0。
    let around = |left, top, right, bottom| frame_of(Rect { left, top, right, bottom }, SCREEN);
    assert_eq!(around(-128, -96, 128, 96), Rect { left: -3388, top: -2538, right: 3388, bottom: 2538 });
    assert_eq!(around(5, 6, 5, 6), Rect { left: 132, top: 159, right: 132, bottom: 159 });
    assert_eq!(around(0, 0, -1, -1), Rect { left: 0, top: 0, right: -26, bottom: -26 });
    let given = Rect { left: 10, top: 20, right: 3000, bottom: 4000 };
    let bytes = Drawing::default().enhanced_bytes(&Heading { frame: Some(given), description: Vec::new(), device: SCREEN });
    assert_eq!([word(&bytes, 24), word(&bytes, 28), word(&bytes, 32), word(&bytes, 36)], [10, 20, 3000, 4000]);
}

#[test]
fn a_backwards_frame_is_refused() {
    let frame = |left, top, right, bottom| Rect { left, top, right, bottom };
    assert!(accepts(frame(10, 10, 10, 10)) && accepts(frame(0, 0, 0, 100)) && accepts(frame(-5, -6, 7, 8)));
    assert!(!accepts(frame(10, 10, 9, 20)) && !accepts(frame(10, 10, 20, 9)) && !accepts(frame(300, 400, 10, 20)));
}

#[test]
fn a_description_ends_at_the_first_two_nuls() {
    let units: Vec<u16> = "a\0bc\0\0d".encode_utf16().collect();
    assert_eq!(description_length(&units), Some(6));
    assert_eq!(description_length(&[0, 0, 5]), Some(2));
    assert_eq!(description_length(&[1, 0, 2, 0]), None);
}

#[test]
fn a_recording_without_lines_is_the_measured_bytes() {
    // guest/gdimeta.golden の bytes (wmf.0 と emf.0)。
    assert_eq!(spelled(&Drawing::default().windows_bytes()), "0100090000030C0000000000030000000000030000000000");
    let heading = Heading { frame: None, description: Vec::new(), device: SCREEN };
    assert_eq!(
        spelled(&Drawing::default().enhanced_bytes(&heading)),
        "010000006C0000000000000000000000FFFFFFFFFFFFFFFF0000000000000000E6FFFFFFE6FFFFFF20454D460000010080000000020000000100000000000000000000000000000000040000000300000F010000CB00000000000000000000000000000055220400C01903000E00000014000000000000001000000014000000"
    );
}

#[test]
fn a_recording_with_lines_is_the_measured_bytes() {
    // guest/gdimeta.golden の bytes (wmf.1)。
    let records = [Record::MoveTo(Point { x: 3, y: 4 }), Record::LineTo(Point { x: 20, y: 30 }), Record::LineTo(Point { x: -5, y: 7 }), Record::MoveTo(Point { x: 100, y: -100 })];
    assert_eq!(
        spelled(&drawn(&records).windows_bytes()),
        "010009000003200000000000050000000000050000001402040003000500000013021E0014000500000013020700FBFF0500000014029CFF6400030000000000"
    );
}

#[test]
fn a_header_is_cut_to_the_versions() {
    let heading = Heading { frame: None, description: "a\0\0".encode_utf16().collect(), device: SCREEN };
    let bytes = Drawing::default().enhanced_bytes(&heading);
    assert_eq!(header_size(&bytes), Some(116));
    assert_eq!(header_copy(&bytes, 87), None);
    for (size, length) in [(88, 88), (99, 88), (100, 100), (107, 100), (108, 108), (4000, 108)] {
        let copy = header_copy(&bytes, size).unwrap();
        assert_eq!(copy.len(), length);
        assert_eq!(header_size(&copy), Some(u32::try_from(length).unwrap()));
        assert_eq!(copy[8..], bytes[8..length]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_position_follows_the_last_record(records in prop::collection::vec(record(), 0..20), to in point()) {
        let mut drawing = drawn(&records);
        let last = records.last().map_or(Point { x: 0, y: 0 }, |record| match *record {
            Record::MoveTo(point) | Record::LineTo(point) => point,
        });
        prop_assert_eq!(drawing.position(), last);
        prop_assert_eq!(drawing.move_to(to), last);
        prop_assert_eq!(drawing.position(), to);
        drawing.line_to(last);
        prop_assert_eq!(drawing.position(), last);
    }

    #[test]
    fn the_bounds_hold_every_line(records in prop::collection::vec(record(), 0..20)) {
        let bounds = drawn(&records).bounds();
        let mut at = Point { x: 0, y: 0 };
        let mut ends = Vec::new();
        for record in &records {
            match *record {
                Record::MoveTo(to) => at = to,
                Record::LineTo(to) => {
                    ends.extend([at, to]);
                    at = to;
                }
            }
        }
        if ends.is_empty() {
            prop_assert_eq!(bounds, Rect { left: 0, top: 0, right: -1, bottom: -1 });
        } else {
            prop_assert_eq!(Some(bounds.left), ends.iter().map(|end| end.x).min());
            prop_assert_eq!(Some(bounds.right), ends.iter().map(|end| end.x).max());
            prop_assert_eq!(Some(bounds.top), ends.iter().map(|end| end.y).min());
            prop_assert_eq!(Some(bounds.bottom), ends.iter().map(|end| end.y).max());
        }
    }

    #[test]
    fn windows_bytes_say_their_own_size(records in prop::collection::vec(record(), 0..20)) {
        let bytes = drawn(&records).windows_bytes();
        let words = usize::try_from(word(&bytes, 6)).unwrap();
        prop_assert_eq!(words.checked_mul(2), Some(bytes.len()));
        prop_assert_eq!(Some(bytes.len()), records.len().checked_mul(10).and_then(|size| size.checked_add(24)));
    }

    #[test]
    fn enhanced_bytes_say_their_own_size(records in prop::collection::vec(record(), 0..20), units in prop::collection::vec(1u16..0x80, 0..9)) {
        let description: Vec<u16> = if units.is_empty() { units } else { units.into_iter().chain([0, 0]).collect() };
        let bytes = drawn(&records).enhanced_bytes(&Heading { frame: None, description: description.clone(), device: SCREEN });
        prop_assert_eq!(usize::try_from(word(&bytes, 48)).unwrap(), bytes.len());
        prop_assert_eq!(Some(usize::try_from(word(&bytes, 52)).unwrap()), records.len().checked_add(2));
        prop_assert_eq!(usize::try_from(word(&bytes, 60)).unwrap(), description.len());
        let mut at = usize::try_from(header_size(&bytes).unwrap()).unwrap();
        prop_assert_eq!(at % 4, 0);
        for record in &records {
            let (kind, point) = match *record {
                Record::MoveTo(point) => (27, point),
                Record::LineTo(point) => (54, point),
            };
            let (fields, _) = bytes[at..].as_chunks::<4>();
            let got: Vec<u32> = fields.iter().take(4).map(|field| u32::from_le_bytes(*field)).collect();
            prop_assert_eq!(got, vec![kind, 16, point.x.cast_unsigned(), point.y.cast_unsigned()]);
            at = at.checked_add(16).unwrap();
        }
        prop_assert_eq!(&bytes[at..], &[14, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 20, 0, 0, 0]);
    }

    #[test]
    fn frames_are_judged_and_converted_side_by_side(left in -10_000..10_000i32, top in -10_000..10_000i32, right in -10_000..10_000i32, bottom in -10_000..10_000i32) {
        let bounds = Rect { left, top, right, bottom };
        prop_assert_eq!(accepts(bounds), right >= left && bottom >= top);
        let frame = frame_of(bounds, SCREEN);
        // 装置の画素が 0.01 mm より大きいので、順序は保たれ、原点に対して対称。
        prop_assert_eq!(accepts(frame), accepts(bounds));
        let mirrored = frame_of(Rect { left: left.wrapping_neg(), top: top.wrapping_neg(), right: right.wrapping_neg(), bottom: bottom.wrapping_neg() }, SCREEN);
        prop_assert_eq!((mirrored.left, mirrored.top), (frame.left.wrapping_neg(), frame.top.wrapping_neg()));
    }

    #[test]
    fn a_description_stops_at_the_first_pair_of_nuls(text in prop::collection::vec(1u16..100, 0..6), tail in prop::collection::vec(0u16..3, 0..6)) {
        let units: Vec<u16> = text.iter().copied().chain([0, 0]).chain(tail).collect();
        prop_assert_eq!(description_length(&units), text.len().checked_add(2));
    }

    #[test]
    fn a_header_copy_is_a_prefix_with_its_own_size(size in 0u32..300, records in prop::collection::vec(record(), 0..4)) {
        let bytes = drawn(&records).enhanced_bytes(&Heading { frame: None, description: vec![65, 0, 0], device: SCREEN });
        match header_copy(&bytes, size) {
            None => prop_assert!(size < 88),
            Some(header) => {
                let told = header_size(&header);
                prop_assert_eq!(told, u32::try_from(header.len()).ok());
                prop_assert!(header.len() <= 108 && u32::try_from(header.len()).unwrap() <= size);
                prop_assert_eq!(header.get(8..), bytes.get(8..header.len()));
            }
        }
    }
}

proptest! {
    #[test]
    fn a_recording_closes_the_drawing_it_holds(x in any::<i32>(), y in any::<i32>()) {
        let mut recording = Recording::Windows(Drawing::default());
        recording.drawing_mut().move_to(sake_geom::Point { x, y });
        let mut drawing = Drawing::default();
        drawing.move_to(sake_geom::Point { x, y });
        prop_assert_eq!(recording.format(), Format::Windows);
        prop_assert_eq!(recording.bytes(), drawing.windows_bytes());
    }
}
